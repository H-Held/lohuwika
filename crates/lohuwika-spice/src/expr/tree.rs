// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Expression syntax tree, name resolution and constant folding.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use super::curve::CurveTable;
use super::func::find_func;
use super::tape::{apply_constant, compile, CompileOptions};
use lohuwika_core::expr::OpCode;

/// Error in an expression (syntax, unknown names or functions, limits).
///
/// The message is the diagnostic text of the C++ reference, for example
/// `unknown function 'foo'`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprError {
    message: String,
}

impl ExprError {
    /// Error with message `msg`.
    pub fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
        }
    }
    /// Diagnostic text.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ExprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ExprError {}

/// Name of the time derivative `ddt(x)`. Only part expressions may use it (LoHuWiKa#216): the
/// part builder turns it into a charge element before the tape is made.
pub const DDT: &str = "ddt";

/// Error of `ddt()` outside a part expression.
pub const DDT_OUTSIDE: &str = "E0500: ddt() is only allowed in part expressions";

/// Kind of a tree node with its payload.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    /// Constant.
    Number(f64),
    /// Bare identifier (parameter, `time`, `pi`, `temper` before resolve).
    Name(String),
    /// Simulation time.
    Time,
    /// `v(name)` or `v(name, name2)`.
    Voltage {
        /// First node.
        name: String,
        /// Second node of `v(a,b)`.
        name2: Option<String>,
    },
    /// `i(name)`: current of a voltage source, inductor or B-V source.
    Current(String),
    /// Unary operator `-`, `+` or `!` applied to `args[0]`.
    Unary(&'static str),
    /// Binary operator applied to `args[0]` and `args[1]`.
    Binary(&'static str),
    /// `args[0] ? args[1] : args[2]`.
    Ternary,
    /// Function call with `args`.
    Call(String),
    /// Curve of a part file at `args[0]`.
    Curve(Arc<CurveTable>),
}

/// Node of the expression tree (immutable once built).
#[derive(Debug, Clone)]
pub struct ExprNode {
    /// Kind and payload.
    pub kind: ExprKind,
    /// Operands or call arguments.
    pub args: Vec<ExprPtr>,
}

impl Drop for ExprNode {
    /// Drops the subtree without recursion: a long chain (`1+1+...`) is a deep tree, and
    /// discarding it (for example after a depth error) must not exhaust the stack.
    fn drop(&mut self) {
        let mut pending: Vec<ExprPtr> = std::mem::take(&mut self.args);
        while let Some(child) = pending.pop() {
            if let Ok(mut node) = Arc::try_unwrap(child) {
                pending.append(&mut node.args);
            }
        }
    }
}

/// Shared expression tree.
pub type ExprPtr = Arc<ExprNode>;

pub(crate) fn node(kind: ExprKind, args: Vec<ExprPtr>) -> ExprPtr {
    Arc::new(ExprNode { kind, args })
}

pub(crate) fn number(v: f64) -> ExprPtr {
    node(ExprKind::Number(v), Vec::new())
}

fn with_args(e: &ExprPtr, args: Vec<ExprPtr>) -> ExprPtr {
    node(e.kind.clone(), args)
}

/// Parameter lookup callback.
pub type ParamFn<'a> = Box<dyn Fn(&str) -> Option<f64> + 'a>;
/// Node or device renaming callback.
pub type NameFn<'a> = Box<dyn Fn(&str) -> String + 'a>;

/// Name resolution callbacks of [`resolve`]. Missing callbacks keep names unchanged.
#[derive(Default)]
pub struct Resolver<'a> {
    /// Value of a parameter, `None` when unknown.
    pub param: Option<ParamFn<'a>>,
    /// Flattened node name for a local node name (`v(...)`).
    pub node: Option<NameFn<'a>>,
    /// Flattened device name for a local device name (`i(...)`).
    pub device: Option<NameFn<'a>>,
    /// `true`: `v()`, `i()` and `time` are errors (parameter expressions).
    pub constant_only: bool,
    /// `true`: the name `s` stays, as variable of a transfer function (LoHuWiKa#078). It wins
    /// over a parameter `s`.
    pub laplace: bool,
}

/// Replace parameters by constants, `pi` and `temper` by numbers, `time` by
/// [`ExprKind::Time`], and rename nodes and devices. The input is not modified.
///
/// ```
/// use lohuwika_spice::expr::{parse_expression, resolve, to_string, Resolver};
/// let r = Resolver {
///     param: Some(Box::new(|n: &str| (n == "rbase").then_some(1000.0))),
///     ..Default::default()
/// };
/// let e = resolve(&parse_expression("v(a)*rbase").unwrap(), &r).unwrap();
/// assert_eq!(to_string(&e), "(v(a) * 1000)");
/// ```
///
/// # Errors
/// Unknown names or functions, wrong argument counts and, with
/// [`Resolver::constant_only`], `v()`, `i()` and `time`.
pub fn resolve(e: &ExprPtr, r: &Resolver<'_>) -> Result<ExprPtr, ExprError> {
    /// Work of the iterative walk: visit a node, or rebuild it from its resolved operands
    /// (the operands are the last `args.len()` values of `out`).
    enum Task<'a> {
        Visit(&'a ExprPtr),
        Build(&'a ExprPtr),
    }
    let mut tasks = vec![Task::Visit(e)];
    let mut out: Vec<ExprPtr> = Vec::new();
    while let Some(task) = tasks.pop() {
        match task {
            Task::Visit(n) => {
                if let Some(leaf) = resolve_leaf(n, r)? {
                    out.push(leaf);
                } else {
                    tasks.push(Task::Build(n));
                    for a in n.args.iter().rev() {
                        tasks.push(Task::Visit(a));
                    }
                }
            }
            Task::Build(n) => {
                let args = split_last(&mut out, n.args.len())?;
                out.push(with_args(n, args));
            }
        }
    }
    out.pop()
        .ok_or_else(|| ExprError::new("internal: resolve stack"))
}

/// Resolution of a node without operands: `Some` with the result for leaves, `None` for
/// an operator or call whose operands are resolved next. Checks of the node itself come
/// before its operands, as in the recursive definition.
fn resolve_leaf(e: &ExprPtr, r: &Resolver<'_>) -> Result<Option<ExprPtr>, ExprError> {
    let leaf = match &e.kind {
        ExprKind::Number(_) => e.clone(),
        ExprKind::Time => {
            if r.constant_only {
                return Err(ExprError::new("'time' in a parameter expression"));
            }
            e.clone()
        }
        ExprKind::Name(name) if r.laplace && name == "s" => e.clone(),
        ExprKind::Name(name) => {
            if let Some(v) = r.param.as_ref().and_then(|p| p(name)) {
                return Ok(Some(number(v)));
            }
            if name == "time" {
                if r.constant_only {
                    return Err(ExprError::new("'time' in a parameter expression"));
                }
                return Ok(Some(node(ExprKind::Time, Vec::new())));
            }
            if name == "pi" {
                return Ok(Some(number(std::f64::consts::PI)));
            }
            if name == "temper" {
                return Ok(Some(number(27.0)));
            }
            return Err(ExprError::new(format!("unknown name '{name}'")));
        }
        ExprKind::Voltage { name, name2 } => {
            if r.constant_only {
                return Err(ExprError::new(format!(
                    "v({name}) in a parameter expression"
                )));
            }
            let kind = match &r.node {
                Some(f) => ExprKind::Voltage {
                    name: f(name.as_str()),
                    name2: name2.as_ref().map(|n2| f(n2.as_str())),
                },
                None => e.kind.clone(),
            };
            node(kind, Vec::new())
        }
        ExprKind::Current(name) => {
            if r.constant_only {
                return Err(ExprError::new(format!(
                    "i({name}) in a parameter expression"
                )));
            }
            let kind = match &r.device {
                Some(f) => ExprKind::Current(f(name.as_str())),
                None => e.kind.clone(),
            };
            node(kind, Vec::new())
        }
        ExprKind::Call(name) if name == DDT => return Err(ExprError::new(DDT_OUTSIDE)),
        ExprKind::Call(name) => {
            let f = find_func(name)
                .ok_or_else(|| ExprError::new(format!("unknown function '{name}'")))?;
            if e.args.len() != f.arity {
                return Err(ExprError::new(format!(
                    "function '{name}' expects {} argument(s), got {}",
                    f.arity,
                    e.args.len()
                )));
            }
            return Ok(None);
        }
        ExprKind::Unary(_) | ExprKind::Binary(_) | ExprKind::Ternary | ExprKind::Curve(_) => {
            return Ok(None)
        }
    };
    Ok(Some(leaf))
}

/// Remove and return the last `n` values of `out`, in order.
fn split_last(out: &mut Vec<ExprPtr>, n: usize) -> Result<Vec<ExprPtr>, ExprError> {
    let at = out
        .len()
        .checked_sub(n)
        .ok_or_else(|| ExprError::new("internal: expression stack"))?;
    Ok(out.split_off(at))
}

/// `e` may have several parents: a walk must not visit it once per parent, that takes
/// exponential time (LoHuWiKa#261).
fn is_shared(e: &ExprPtr) -> bool {
    !e.args.is_empty() && Arc::strong_count(e) > 1
}

/// Structural equality. Iterative: the derived implementation recurses over the tree.
impl PartialEq for ExprNode {
    fn eq(&self, other: &Self) -> bool {
        if self.kind != other.kind || self.args.len() != other.args.len() {
            return false;
        }
        let mut pairs: Vec<(&ExprPtr, &ExprPtr)> =
            self.args.iter().zip(other.args.iter()).collect();
        // Pairs of shared nodes, each compared once.
        let mut seen = HashSet::new();
        while let Some((a, b)) = pairs.pop() {
            if is_shared(a) && is_shared(b) && !seen.insert((Arc::as_ptr(a), Arc::as_ptr(b))) {
                continue;
            }
            if a.kind != b.kind || a.args.len() != b.args.len() {
                return false;
            }
            pairs.extend(a.args.iter().zip(b.args.iter()));
        }
        true
    }
}

/// Opcode of a unary or binary operator node. Unary `+` has no opcode (dropped by fold).
pub(crate) fn op_of(e: &ExprNode) -> Option<OpCode> {
    match e.kind {
        ExprKind::Unary(op) => Some(if op == "-" { OpCode::Neg } else { OpCode::Not }),
        ExprKind::Binary(op) => Some(match op {
            "+" => OpCode::Add,
            "-" => OpCode::Sub,
            "*" => OpCode::Mul,
            "/" => OpCode::Div,
            "**" => OpCode::Pow,
            "==" => OpCode::Eq,
            "!=" => OpCode::Ne,
            "<" => OpCode::Lt,
            "<=" => OpCode::Le,
            ">" => OpCode::Gt,
            ">=" => OpCode::Ge,
            "&&" => OpCode::And,
            "||" => OpCode::Or,
            _ => return None,
        }),
        _ => None,
    }
}

/// Constant folding: every subtree without voltages, currents and time becomes a number.
/// `pwr()` with a negative constant base is left for [`compile`] (psa option).
///
/// ```
/// use lohuwika_spice::expr::{fold, parse_expression, resolve, ExprKind, Resolver};
/// let e = resolve(&parse_expression("2*(3+4)").unwrap(), &Resolver::default()).unwrap();
/// assert_eq!(fold(&e).unwrap().kind, ExprKind::Number(14.0));
/// ```
///
/// # Errors
/// Only for trees that were not resolved: unknown function, or a wrong argument count
/// (the same checks as [`resolve`], so that folding never evaluates a short argument list).
pub fn fold(e: &ExprPtr) -> Result<ExprPtr, ExprError> {
    /// Work of the iterative walk: fold a node, or rebuild it from its folded operands.
    enum Task<'a> {
        Visit(&'a ExprPtr),
        Build(&'a ExprPtr),
    }
    let mut tasks = vec![Task::Visit(e)];
    let mut out: Vec<ExprPtr> = Vec::new();
    // Results of shared nodes.
    let mut done: HashMap<*const ExprNode, ExprPtr> = HashMap::new();
    while let Some(task) = tasks.pop() {
        match task {
            Task::Visit(n) => {
                if let Some(folded) = done.get(&Arc::as_ptr(n)) {
                    out.push(folded.clone());
                    continue;
                }
                if let ExprKind::Call(name) = &n.kind {
                    let arity = match find_func(name) {
                        Some(f) => f.arity,
                        None if name == DDT => 1,
                        None => return Err(ExprError::new(format!("unknown function '{name}'"))),
                    };
                    if n.args.len() != arity {
                        return Err(ExprError::new(format!(
                            "function '{name}' expects {arity} argument(s), got {}",
                            n.args.len()
                        )));
                    }
                }
                if n.args.is_empty() {
                    out.push(n.clone());
                } else {
                    tasks.push(Task::Build(n));
                    for a in n.args.iter().rev() {
                        tasks.push(Task::Visit(a));
                    }
                }
            }
            Task::Build(n) => {
                let args = split_last(&mut out, n.args.len())?;
                let folded = fold_node(n, args)?;
                if is_shared(n) {
                    done.insert(Arc::as_ptr(n), folded.clone());
                }
                out.push(folded);
            }
        }
    }
    out.pop()
        .ok_or_else(|| ExprError::new("internal: fold stack"))
}

/// Fold of a node whose operands have been folded to `args`.
fn fold_node(e: &ExprPtr, args: Vec<ExprPtr>) -> Result<ExprPtr, ExprError> {
    let all_const = args.iter().all(|a| matches!(a.kind, ExprKind::Number(_)));
    if let (ExprKind::Ternary, ExprKind::Number(c)) = (&e.kind, &args[0].kind) {
        return Ok(if *c != 0.0 {
            args[1].clone()
        } else {
            args[2].clone()
        });
    }
    if matches!(e.kind, ExprKind::Unary("+")) {
        return Ok(args[0].clone());
    }
    if matches!(&e.kind, ExprKind::Call(n) if n == DDT) {
        // The derivative of a constant is 0.
        return Ok(if all_const {
            number(0.0)
        } else {
            with_args(e, args)
        });
    }
    let pwr_negative = matches!(&e.kind, ExprKind::Call(n) if n == "pwr")
        && all_const
        && matches!(args[0].kind, ExprKind::Number(v) if v < 0.0);
    if !all_const || pwr_negative {
        return Ok(with_args(e, args));
    }
    let values: Vec<f64> = args
        .iter()
        .map(|a| match a.kind {
            ExprKind::Number(v) => v,
            _ => f64::NAN,
        })
        .collect();
    if let ExprKind::Curve(c) = &e.kind {
        // Outside of a required range the node stays: the run has to report it.
        let inside = |(low, high)| (low..=high).contains(&values[0]);
        return Ok(if c.required_range().map_or(true, inside) {
            number(c.at(values[0]).0)
        } else {
            with_args(e, args)
        });
    }
    let op = match &e.kind {
        ExprKind::Call(name) => find_func(name)
            .map(|f| f.op)
            .ok_or_else(|| ExprError::new(format!("unknown function '{name}'")))?,
        ExprKind::Ternary => OpCode::Select,
        _ => op_of(e).ok_or_else(|| ExprError::new("internal: operator without opcode"))?,
    };
    Ok(number(apply_constant(op, &values)))
}

/// Value of a constant tree (after [`resolve`]).
///
/// # Errors
/// [`ExprError`] when the tree still contains voltages, currents or time.
pub fn evaluate_constant(e: &ExprPtr) -> Result<f64, ExprError> {
    let f = fold(e)?;
    if let ExprKind::Number(v) = f.kind {
        return Ok(v);
    }
    let t = compile(&f, &CompileOptions::default())?;
    if !t.controls.is_empty() {
        return Err(ExprError::new(format!(
            "expression is not constant: {}",
            to_string(e)
        )));
    }
    Ok(lohuwika_core::expr::evaluate::<f64>(&t, &[]))
}

/// Human-readable, fully parenthesised form of a tree (reports and tests).
///
/// ```
/// use lohuwika_spice::expr::{parse_expression, to_string};
/// let e = parse_expression("v(pi,n)*v(0)").unwrap();
/// assert_eq!(to_string(&e), "(v(pi,n) * v(0))");
/// ```
pub fn to_string(e: &ExprPtr) -> String {
    /// Pending output: a node, or fixed text between the operands.
    enum Item<'a> {
        Node(&'a ExprPtr),
        Text(&'a str),
    }
    let mut out = String::new();
    let mut todo = vec![Item::Node(e)];
    while let Some(item) = todo.pop() {
        let n = match item {
            Item::Text(s) => {
                out.push_str(s);
                continue;
            }
            Item::Node(n) => n,
        };
        let parts: Vec<Item<'_>> = match &n.kind {
            ExprKind::Number(v) => {
                out.push_str(&super::format::fmt_g17(*v));
                continue;
            }
            ExprKind::Name(s) => {
                out.push_str(s);
                continue;
            }
            ExprKind::Time => {
                out.push_str("time");
                continue;
            }
            ExprKind::Voltage { name, name2 } => {
                out.push_str("v(");
                out.push_str(name);
                if let Some(n2) = name2 {
                    out.push(',');
                    out.push_str(n2);
                }
                out.push(')');
                continue;
            }
            ExprKind::Current(s) => {
                out.push_str("i(");
                out.push_str(s);
                out.push(')');
                continue;
            }
            ExprKind::Unary(op) => vec![
                Item::Text("("),
                Item::Text(op),
                Item::Node(&n.args[0]),
                Item::Text(")"),
            ],
            ExprKind::Binary(op) => vec![
                Item::Text("("),
                Item::Node(&n.args[0]),
                Item::Text(" "),
                Item::Text(op),
                Item::Text(" "),
                Item::Node(&n.args[1]),
                Item::Text(")"),
            ],
            ExprKind::Ternary => vec![
                Item::Text("("),
                Item::Node(&n.args[0]),
                Item::Text(" ? "),
                Item::Node(&n.args[1]),
                Item::Text(" : "),
                Item::Node(&n.args[2]),
                Item::Text(")"),
            ],
            ExprKind::Curve(c) => vec![
                Item::Text(c.name()),
                Item::Text("("),
                Item::Node(&n.args[0]),
                Item::Text(")"),
            ],
            ExprKind::Call(name) => {
                let mut parts = vec![Item::Text(name.as_str()), Item::Text("(")];
                for (k, a) in n.args.iter().enumerate() {
                    if k > 0 {
                        parts.push(Item::Text(", "));
                    }
                    parts.push(Item::Node(a));
                }
                parts.push(Item::Text(")"));
                parts
            }
        };
        todo.extend(parts.into_iter().rev());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::parse_expression;

    fn tree(text: &str) -> ExprPtr {
        parse_expression(text).expect("parses")
    }

    fn folded(text: &str) -> String {
        to_string(&fold(&tree(text)).expect("folds"))
    }

    #[test]
    fn a_constant_condition_picks_its_branch() {
        assert_eq!(folded("2 > 1 ? v(a) : v(b)"), "v(a)");
        assert_eq!(folded("0 ? v(a) : v(b)"), "v(b)");
        // A condition of the circuit stays.
        assert_eq!(folded("v(c) ? 1 : 2"), "(v(c) ? 1 : 2)");
    }

    #[test]
    fn a_unary_plus_is_dropped() {
        assert_eq!(folded("+v(a)"), "v(a)");
        assert_eq!(folded("-v(a)"), "(-v(a))");
    }

    #[test]
    fn pwr_with_a_negative_constant_base_is_left_for_the_compiler() {
        // The result depends on the psa option, which only compile() knows.
        assert_eq!(folded("pwr(-2, 3)"), "pwr(-2, 3)");
        assert_eq!(folded("pwr(2, 3)"), "8");
        // pow is |x|^y (ngspice B sources).
        assert_eq!(folded("pow(-2, 3)"), "8");
    }

    #[test]
    fn the_derivative_of_a_constant_is_zero() {
        assert_eq!(folded("ddt(2*3)"), "0");
        assert_eq!(folded("ddt(v(a))"), "ddt(v(a))");
    }

    #[test]
    fn ddt_takes_one_argument_and_only_parts_may_use_it() {
        let e = fold(&tree("ddt(1, 2)")).expect_err("two arguments");
        assert_eq!(e.message(), "function 'ddt' expects 1 argument(s), got 2");
        let e = resolve(&tree("ddt(v(a))"), &Resolver::default()).expect_err("outside");
        assert_eq!(e.message(), DDT_OUTSIDE);
    }

    #[test]
    fn nodes_and_devices_are_renamed_by_their_own_callback() {
        let r = Resolver {
            node: Some(Box::new(|n: &str| format!("x1.{n}"))),
            device: Some(Box::new(|n: &str| format!("d.{n}"))),
            ..Default::default()
        };
        let e = resolve(&tree("v(a,b) + i(v1)"), &r).expect("resolves");
        assert_eq!(to_string(&e), "(v(x1.a,x1.b) + i(d.v1))");
    }

    #[test]
    fn the_laplace_variable_s_wins_over_a_parameter_s() {
        let resolver = |laplace| Resolver {
            param: Some(Box::new(|_: &str| Some(5.0))),
            laplace,
            ..Default::default()
        };
        let show =
            |laplace| to_string(&resolve(&tree("s*k"), &resolver(laplace)).expect("resolves"));
        assert_eq!(show(true), "(s * 5)");
        assert_eq!(show(false), "(5 * 5)");
    }

    #[test]
    fn a_current_or_time_is_not_constant() {
        for (text, shown) in [("i(v1)", "i(v1)"), ("2*time", "(2 * time)")] {
            let e = resolve(&tree(text), &Resolver::default()).expect("resolves");
            let err = evaluate_constant(&e).expect_err(text);
            assert_eq!(
                err.message(),
                format!("expression is not constant: {shown}")
            );
        }
    }

    #[test]
    fn trees_are_equal_only_with_the_same_kinds_and_operands() {
        assert!(tree("min(v(a), 2) + 1") == tree("min(v(a),2)+1"));
        for other in [
            "min(v(a), 3) + 1",
            "min(v(b), 2) + 1",
            "max(v(a), 2) + 1",
            "v(a) + 1",
            // Only the root differs.
            "min(v(a), 2) - 1",
        ] {
            assert!(tree("min(v(a), 2) + 1") != tree(other), "{other}");
        }
    }
}
