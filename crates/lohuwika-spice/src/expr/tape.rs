// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Flat tape: postfix code with a constant pool, control references, common
//! subexpression registers and time breakpoints.

use std::collections::HashMap;
use std::sync::Arc;

use super::curve::CurveTable;
use super::eval::evaluate;
use super::func::find_func;
use super::tree::{fold, op_of, ExprError, ExprKind, ExprNode, ExprPtr};

/// Maximum stack depth of a tape (fixed-size stack in [`evaluate`]).
pub const TAPE_MAX_STACK: usize = 64;
/// Maximum number of common-subexpression registers of a tape.
pub const TAPE_MAX_REGISTERS: usize = 64;
/// Most instructions of a tape. Only an expression that needs far more registers than there
/// are, each used by the next one, reaches it.
const TAPE_MAX_CODE: usize = 1 << 20;

/// Opcodes of the tape (postfix, fixed stack). Operands are read from the top of stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpCode {
    /// Push `constants[arg]`.
    Const,
    /// Push `controls[arg]`.
    Control,
    /// Push register `arg` (common subexpression).
    Load,
    /// Copy top of stack into register `arg` (no pop).
    Store,
    /// Negate.
    Neg,
    /// Logical not (1 for 0, else 0).
    Not,
    /// Addition.
    Add,
    /// Subtraction.
    Sub,
    /// Multiplication.
    Mul,
    /// Division.
    Div,
    /// `<` (1 or 0).
    Lt,
    /// `<=`.
    Le,
    /// `>`.
    Gt,
    /// `>=`.
    Ge,
    /// `==`.
    Eq,
    /// `!=`.
    Ne,
    /// `&&` on values (1 or 0).
    And,
    /// `||` on values (1 or 0).
    Or,
    /// `c a b -> c != 0 ? a : b`.
    Select,
    /// `|a|^b`.
    Pow,
    /// `|a|^constants[arg]`.
    PowC,
    /// `sign(a)|a|^b`.
    Pwr,
    /// `sign(a)|a|^constants[arg]`.
    PwrC,
    /// `a*a` (replaces `PowC` with exponent 2; same value and derivative).
    Sqr,
    /// Smaller of two (`b < a ? b : a`).
    Min,
    /// Larger of two (`a < b ? b : a`).
    Max,
    /// Absolute value.
    Abs,
    /// Square root.
    Sqrt,
    /// Exponential.
    Exp,
    /// Natural logarithm.
    Ln,
    /// Base-10 logarithm.
    Log10,
    /// Hyperbolic tangent.
    Tanh,
    /// Sine.
    Sin,
    /// Cosine.
    Cos,
    /// Tangent.
    Tan,
    /// Arc tangent.
    Atan,
    /// Hyperbolic sine.
    Sinh,
    /// Hyperbolic cosine.
    Cosh,
    /// Floor.
    Floor,
    /// Ceiling.
    Ceil,
    /// Unit step `u(x)` (0.5 at 0).
    Step,
    /// Sign: 1, -1 or 0.
    Sgn,
    /// `x > 0 ? x : 0`.
    Uramp,
    /// `x lo hi -> clamp(x, lo, hi)`.
    Limit,
    /// `curves[arg]` at `x`.
    Curve,
}

/// One tape instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instr {
    /// Operation.
    pub op: OpCode,
    /// Operand index (constant, control, register) where the opcode uses one.
    pub arg: u32,
}

/// Kind of a control value read by a tape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    /// Voltage of a node.
    Node,
    /// Current of a device.
    Current,
    /// Simulation time.
    Time,
}

/// Control quantity read by a tape (`controls[k]` is the value passed for it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlRef {
    /// Kind of control.
    pub kind: ControlKind,
    /// Node or device name; empty for time.
    pub name: String,
}

/// Compiled expression: postfix code, constants, controls and time breakpoints.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tape {
    /// Instructions in execution order.
    pub code: Vec<Instr>,
    /// Constant pool.
    pub constants: Vec<f64>,
    /// Curves of part files.
    pub curves: Vec<Arc<CurveTable>>,
    /// Controls in order of first appearance (unique).
    pub controls: Vec<ControlRef>,
    /// Sorted, unique times where the expression changes behaviour (`c` of `u(time-c)`,
    /// `time > c`, ...).
    pub breakpoints: Vec<f64>,
    /// Largest stack depth used by [`evaluate`].
    pub max_stack: usize,
    /// Number of common-subexpression registers used.
    pub registers: usize,
}

impl Tape {
    /// Control names in the form the circuit expects: nodes by name, time as `#T`,
    /// currents as `i(<device>)` (the caller maps them to `#I<n>`).
    ///
    /// ```
    /// use lohuwika_spice::expr::{compile, parse_expression, resolve, CompileOptions, Resolver};
    /// let e = resolve(&parse_expression("u(time-4m)*v(a)").unwrap(), &Resolver::default()).unwrap();
    /// let t = compile(&e, &CompileOptions::default()).unwrap();
    /// assert_eq!(t.control_names(), vec!["#T".to_owned(), "a".to_owned()]);
    /// ```
    pub fn control_names(&self) -> Vec<String> {
        self.controls
            .iter()
            .map(|c| match c.kind {
                ControlKind::Node => c.name.clone(),
                ControlKind::Time => "#T".to_owned(),
                ControlKind::Current => format!("i({})", c.name),
            })
            .collect()
    }
}

/// Options of [`compile`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CompileOptions {
    /// ngspice option `ngbehavior=psa`: `pwr(x,y) = |x|^y` (default: `sign(x)|x|^y`).
    pub psa: bool,
}

/// Evaluate one operation on constant arguments with the tape semantics.
pub(crate) fn apply_constant(op: OpCode, args: &[f64]) -> f64 {
    let mut t = Tape::default();
    for (k, &a) in args.iter().enumerate() {
        t.constants.push(a);
        t.code.push(Instr {
            op: OpCode::Const,
            arg: k as u32,
        });
    }
    t.code.push(Instr { op, arg: 0 });
    evaluate::<f64>(&t, &[])
}

/// Affine form `a*time + b` of `e`, or `None` when it is not affine in time. Iterative.
fn affine_time(root: &ExprPtr) -> Option<(f64, f64)> {
    /// Work of the walk: visit a node, or combine the values of its operands.
    enum Task<'a> {
        Visit(&'a ExprPtr),
        Unary(&'static str),
        Binary(&'static str),
    }
    let mut tasks = vec![Task::Visit(root)];
    let mut vals: Vec<(f64, f64)> = Vec::new();
    while let Some(task) = tasks.pop() {
        match task {
            Task::Visit(e) => match &e.kind {
                ExprKind::Number(v) => vals.push((0.0, *v)),
                ExprKind::Time => vals.push((1.0, 0.0)),
                ExprKind::Unary(op) => {
                    tasks.push(Task::Unary(op));
                    tasks.push(Task::Visit(e.args.first()?));
                }
                ExprKind::Binary(op) => {
                    tasks.push(Task::Binary(op));
                    tasks.push(Task::Visit(e.args.get(1)?));
                    tasks.push(Task::Visit(e.args.first()?));
                }
                _ => return None,
            },
            Task::Unary(op) => {
                let (a, b) = vals.pop()?;
                vals.push(if op == "-" { (-a, -b) } else { (a, b) });
            }
            Task::Binary(op) => {
                let (ay, by) = vals.pop()?;
                let (ax, bx) = vals.pop()?;
                vals.push(match op {
                    "+" => (ax + ay, bx + by),
                    "-" => (ax - ay, bx - by),
                    "*" if ax == 0.0 => (bx * ay, bx * by),
                    "*" if ay == 0.0 => (by * ax, by * bx),
                    "/" if ay == 0.0 && by != 0.0 => (ax / by, bx / by),
                    _ => return None,
                });
            }
        }
    }
    vals.pop()
}

/// Compile a resolved tree to a tape. Constants are folded first; repeated subtrees
/// are computed once and kept in registers.
///
/// ```
/// use lohuwika_spice::expr::{compile, evaluate, parse_expression, resolve, CompileOptions, Resolver};
/// let e = resolve(&parse_expression("v(a)*v(a)+1").unwrap(), &Resolver::default()).unwrap();
/// let t = compile(&e, &CompileOptions::default()).unwrap();
/// assert_eq!(evaluate::<f64>(&t, &[3.0]), 10.0);
/// ```
///
/// # Errors
/// Unknown function or name left in the tree, or the stack or register limit exceeded.
pub fn compile(e: &ExprPtr, opt: &CompileOptions) -> Result<Tape, ExprError> {
    let root = fold(e)?;
    let mut c = Compiler {
        t: Tape::default(),
        opt: *opt,
        ids: HashMap::new(),
        intern: HashMap::new(),
        uses: HashMap::new(),
        reg: HashMap::new(),
        free: Vec::new(),
        consts: HashMap::new(),
        controls: HashMap::new(),
        depth: 0,
    };
    c.count(&root);
    c.emit(&root)?;
    let mut t = c.t;
    t.breakpoints
        .sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    t.breakpoints.dedup();
    Ok(t)
}

/// Work of the code generator. Deferred items run after the operands of their node, in
/// the order of the recursive definition.
enum Task<'a> {
    /// Emit code for a node.
    Emit(&'a ExprPtr),
    /// Emit one instruction.
    Push { op: OpCode, arg: u32, delta: isize },
    /// Emit a power with constant exponent `c` on the top of stack.
    PowConst { op: OpCode, c: f64 },
    /// Store the top of stack in the register of a repeated subtree (if it has one).
    Store(&'a ExprPtr),
}

struct Compiler {
    t: Tape,
    opt: CompileOptions,
    /// Structural id per node, memoised by node address (nodes outlive the compile).
    ids: HashMap<usize, u32>,
    /// Ids of (label, operand ids): two subtrees have the same id when they render the
    /// same (see [`label`]). Keeps the memory linear in the size of the tree.
    intern: HashMap<(String, Vec<u32>), u32>,
    /// Occurrences of each non-leaf subtree, by id.
    uses: HashMap<u32, usize>,
    /// Register of each stored subtree, by id.
    reg: HashMap<u32, usize>,
    /// Registers whose value is not needed any more (LoHuWiKa#261).
    free: Vec<usize>,
    /// Index of each constant by bit pattern (NaN is never shared).
    consts: HashMap<u64, u32>,
    /// Index of each control by kind tag and name.
    controls: HashMap<String, u32>,
    depth: isize,
}

/// Text of a node without its operands, prefixed by its kind. Two nodes have the same
/// label and operands exactly when their [`to_string`] texts agree.
fn label(n: &ExprNode) -> String {
    match &n.kind {
        ExprKind::Number(v) => format!("n{}", super::format::fmt_g17(*v)),
        ExprKind::Name(s) => format!("N{s}"),
        ExprKind::Time => "T".to_owned(),
        ExprKind::Voltage { name, name2: None } => format!("v{name}"),
        ExprKind::Voltage {
            name,
            name2: Some(n2),
        } => format!("V{name}\u{1}{n2}"),
        ExprKind::Current(s) => format!("I{s}"),
        ExprKind::Unary(op) => format!("U{op}"),
        ExprKind::Binary(op) => format!("B{op}"),
        ExprKind::Ternary => "?".to_owned(),
        ExprKind::Call(name) => format!("C{name}"),
        ExprKind::Curve(c) => format!("K{}", c.name()),
    }
}

impl Compiler {
    /// Structural id of `e` (iterative post-order walk; memoised per node).
    fn id(&mut self, e: &ExprPtr) -> u32 {
        let mut stack: Vec<(&ExprPtr, bool)> = vec![(e, false)];
        while let Some((n, ready)) = stack.pop() {
            let addr = std::sync::Arc::as_ptr(n) as usize;
            if self.ids.contains_key(&addr) {
                continue;
            }
            if !ready {
                stack.push((n, true));
                for a in n.args.iter().rev() {
                    if !self.ids.contains_key(&(std::sync::Arc::as_ptr(a) as usize)) {
                        stack.push((a, false));
                    }
                }
                continue;
            }
            let operands: Vec<u32> = n
                .args
                .iter()
                .map(|a| {
                    self.ids
                        .get(&(std::sync::Arc::as_ptr(a) as usize))
                        .copied()
                        .unwrap_or(u32::MAX)
                })
                .collect();
            let next = self.intern.len() as u32;
            let id = *self.intern.entry((label(n), operands)).or_insert(next);
            self.ids.insert(addr, id);
        }
        self.ids
            .get(&(std::sync::Arc::as_ptr(e) as usize))
            .copied()
            .unwrap_or(u32::MAX)
    }

    /// Count the occurrences of each non-leaf subtree. The operands of a subtree are
    /// counted at its first occurrence only.
    fn count(&mut self, root: &ExprPtr) {
        let mut stack: Vec<&ExprPtr> = vec![root];
        while let Some(e) = stack.pop() {
            if e.args.is_empty() {
                continue;
            }
            let id = self.id(e);
            let n = self.uses.entry(id).or_insert(0);
            *n += 1;
            if *n > 1 {
                continue;
            }
            stack.extend(e.args.iter());
        }
    }

    fn push(&mut self, op: OpCode, arg: u32, delta: isize) -> Result<(), ExprError> {
        if self.t.code.len() >= TAPE_MAX_CODE {
            return Err(ExprError::new(format!(
                "expression nested too deeply (more than {TAPE_MAX_CODE} steps)"
            )));
        }
        self.t.code.push(Instr { op, arg });
        self.depth += delta;
        self.t.max_stack = self.t.max_stack.max(self.depth.max(0) as usize);
        if self.t.max_stack > TAPE_MAX_STACK {
            return Err(ExprError::new(format!(
                "expression nested too deeply (stack > {TAPE_MAX_STACK})"
            )));
        }
        Ok(())
    }

    /// Index of a constant (equal values with equal sign are shared; NaN never is).
    fn constant(&mut self, v: f64) -> u32 {
        if !v.is_nan() {
            if let Some(&k) = self.consts.get(&v.to_bits()) {
                return k;
            }
        }
        self.t.constants.push(v);
        let k = (self.t.constants.len() - 1) as u32;
        if !v.is_nan() {
            self.consts.insert(v.to_bits(), k);
        }
        k
    }

    /// Index of a control (deduplicated, order of first appearance).
    fn control(&mut self, kind: ControlKind, name: &str) -> u32 {
        let tag = match kind {
            ControlKind::Node => 'n',
            ControlKind::Current => 'i',
            ControlKind::Time => 't',
        };
        let key = format!("{tag}{name}");
        if let Some(&k) = self.controls.get(&key) {
            return k;
        }
        self.t.controls.push(ControlRef {
            kind,
            name: name.to_owned(),
        });
        let k = (self.t.controls.len() - 1) as u32;
        self.controls.insert(key, k);
        k
    }

    /// Record a breakpoint if `e` is affine in time with a non-zero slope.
    fn breakpoint_from(&mut self, e: &ExprPtr) {
        if let Some((a, b)) = affine_time(e) {
            if a != 0.0 {
                self.t.breakpoints.push(-b / a);
            }
        }
    }

    /// Power with constant exponent `c` on the top of stack; `|x|^2` becomes `Sqr`.
    fn pow_const(&mut self, op: OpCode, c: f64) -> Result<(), ExprError> {
        if op == OpCode::PowC && c == 2.0 {
            self.push(OpCode::Sqr, 0, 0)
        } else {
            let k = self.constant(c);
            self.push(op, k, 0)
        }
    }

    /// Emit code for `root` in post-order, reusing registers for repeated subtrees.
    fn emit(&mut self, root: &ExprPtr) -> Result<(), ExprError> {
        let mut tasks: Vec<Task<'_>> = vec![Task::Emit(root)];
        while let Some(task) = tasks.pop() {
            match task {
                Task::Emit(e) => self.visit(e, &mut tasks)?,
                Task::Push { op, arg, delta } => self.push(op, arg, delta)?,
                Task::PowConst { op, c } => self.pow_const(op, c)?,
                Task::Store(e) => self.store(e)?,
            }
        }
        Ok(())
    }

    /// First step of emitting `e`: code for leaves and the register load of a repeated
    /// subtree; for an operator or call, the checks and the deferred items on `tasks`.
    fn visit<'a>(&mut self, e: &'a ExprPtr, tasks: &mut Vec<Task<'a>>) -> Result<(), ExprError> {
        if !e.args.is_empty() {
            let id = self.id(e);
            if let Some(&r) = self.reg.get(&id) {
                let left = self.uses.get_mut(&id).map_or(0, |n| {
                    *n = n.saturating_sub(1);
                    *n
                });
                // `store` keeps one use for itself.
                if left <= 1 {
                    self.reg.remove(&id);
                    self.free.push(r);
                }
                return self.push(OpCode::Load, r as u32, 1);
            }
        }
        match &e.kind {
            ExprKind::Number(v) => {
                let k = self.constant(*v);
                self.push(OpCode::Const, k, 1)
            }
            ExprKind::Time => {
                let k = self.control(ControlKind::Time, "");
                self.push(OpCode::Control, k, 1)
            }
            ExprKind::Voltage { name, name2 } => {
                let k = self.control(ControlKind::Node, name);
                self.push(OpCode::Control, k, 1)?;
                if let Some(n2) = name2 {
                    let k2 = self.control(ControlKind::Node, n2);
                    self.push(OpCode::Control, k2, 1)?;
                    self.push(OpCode::Sub, 0, -1)?;
                }
                Ok(())
            }
            ExprKind::Current(name) => {
                let k = self.control(ControlKind::Current, name);
                self.push(OpCode::Control, k, 1)
            }
            ExprKind::Name(name) => Err(ExprError::new(format!("unresolved name '{name}'"))),
            ExprKind::Unary(op) => {
                tasks.push(Task::Store(e));
                if *op != "+" {
                    tasks.push(Task::Push {
                        op: op_code(e)?,
                        arg: 0,
                        delta: 0,
                    });
                }
                tasks.push(Task::Emit(&e.args[0]));
                Ok(())
            }
            ExprKind::Binary(_) => {
                let op = op_code(e)?;
                if matches!(op, OpCode::Lt | OpCode::Le | OpCode::Gt | OpCode::Ge) {
                    let diff = ExprNode {
                        kind: ExprKind::Binary("-"),
                        args: e.args.clone(),
                    };
                    self.breakpoint_from(&std::sync::Arc::new(diff));
                }
                tasks.push(Task::Store(e));
                if op == OpCode::Pow {
                    if let ExprKind::Number(c) = e.args[1].kind {
                        tasks.push(Task::PowConst {
                            op: OpCode::PowC,
                            c,
                        });
                        tasks.push(Task::Emit(&e.args[0]));
                        return Ok(());
                    }
                }
                tasks.push(Task::Push {
                    op,
                    arg: 0,
                    delta: -1,
                });
                tasks.push(Task::Emit(&e.args[1]));
                tasks.push(Task::Emit(&e.args[0]));
                Ok(())
            }
            ExprKind::Ternary => {
                tasks.push(Task::Store(e));
                tasks.push(Task::Push {
                    op: OpCode::Select,
                    arg: 0,
                    delta: -2,
                });
                for a in e.args.iter().rev() {
                    tasks.push(Task::Emit(a));
                }
                Ok(())
            }
            ExprKind::Curve(c) => {
                // The curve bends or jumps at its points.
                if let Some((a, b)) = affine_time(&e.args[0]).filter(|(a, _)| *a != 0.0) {
                    let times = c.x().iter().map(|x| (x - b) / a);
                    self.t.breakpoints.extend(times);
                }
                let arg = self.t.curves.len() as u32;
                self.t.curves.push(Arc::clone(c));
                tasks.push(Task::Store(e));
                tasks.push(Task::Push {
                    op: OpCode::Curve,
                    arg,
                    delta: 0,
                });
                tasks.push(Task::Emit(&e.args[0]));
                Ok(())
            }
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
                if matches!(f.op, OpCode::Step | OpCode::Uramp) {
                    self.breakpoint_from(&e.args[0]);
                }
                // ngbehavior=psa: pwr() equals pow().
                let fop = if f.op == OpCode::Pwr && self.opt.psa {
                    OpCode::Pow
                } else {
                    f.op
                };
                tasks.push(Task::Store(e));
                if matches!(fop, OpCode::Pow | OpCode::Pwr) {
                    if let ExprKind::Number(c) = e.args[1].kind {
                        let pc = if fop == OpCode::Pow {
                            OpCode::PowC
                        } else {
                            OpCode::PwrC
                        };
                        tasks.push(Task::PowConst { op: pc, c });
                        tasks.push(Task::Emit(&e.args[0]));
                        return Ok(());
                    }
                }
                let delta = 1 - e.args.len() as isize;
                tasks.push(Task::Push {
                    op: fop,
                    arg: 0,
                    delta,
                });
                for a in e.args.iter().rev() {
                    tasks.push(Task::Emit(a));
                }
                Ok(())
            }
        }
    }

    /// Store the value of a repeated subtree in a register (if it has one and a
    /// register is free; otherwise later occurrences are recomputed).
    fn store(&mut self, e: &ExprPtr) -> Result<(), ExprError> {
        let id = self.id(e);
        if self.uses.get(&id).copied().unwrap_or(0) > 1 {
            // A used register only when no new one is left.
            let r = if self.t.registers < TAPE_MAX_REGISTERS {
                self.t.registers += 1;
                self.t.registers - 1
            } else if let Some(r) = self.free.pop() {
                r
            } else {
                return Ok(());
            };
            self.reg.insert(id, r);
            self.push(OpCode::Store, r as u32, 0)?;
        }
        Ok(())
    }
}

/// Opcode of an operator node, for emit.
fn op_code(e: &ExprNode) -> Result<OpCode, ExprError> {
    op_of(e).ok_or_else(|| ExprError::new("internal: operator without opcode"))
}
