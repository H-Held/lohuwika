// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Compiler of a tree into the flat tape of `lohuwika-core` ([`Tape`]): postfix code with a
//! constant pool, control references, common subexpression registers and time breakpoints.

use std::collections::HashMap;
use std::sync::Arc;

use lohuwika_core::expr::{
    evaluate, ControlKind, ControlRef, Instr, OpCode, Tape, TapeCurve, TAPE_MAX_REGISTERS,
    TAPE_MAX_STACK,
};

use super::func::find_func;
use super::tree::{fold, op_of, ExprError, ExprKind, ExprNode, ExprPtr};

/// Most instructions of a tape. Only an expression that needs far more registers than there
/// are, each used by the next one, reaches it.
const TAPE_MAX_CODE: usize = 1 << 20;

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
                self.t.curves.push(Arc::clone(c) as Arc<dyn TapeCurve>);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::{parse_expression, resolve, Resolver};

    fn tree(text: &str) -> ExprPtr {
        resolve(
            &parse_expression(text).expect("parses"),
            &Resolver::default(),
        )
        .expect("resolves")
    }

    fn tape(text: &str, psa: bool) -> Tape {
        compile(&tree(text), &CompileOptions { psa }).expect("compiles")
    }

    fn ops(t: &Tape) -> Vec<OpCode> {
        t.code.iter().map(|i| i.op).collect()
    }

    #[test]
    fn affine_time_reads_slope_and_offset() {
        // All values are exact in binary.
        for (text, want) in [
            ("time", (1.0, 0.0)),
            ("2*time - 4", (2.0, -4.0)),
            ("time*3 + 1", (3.0, 1.0)),
            ("-(time + 2)", (-1.0, -2.0)),
            ("+time/4", (0.25, 0.0)),
            ("8 - time", (-1.0, 8.0)),
        ] {
            assert_eq!(affine_time(&tree(text)), Some(want), "{text}");
        }
    }

    #[test]
    fn a_form_that_is_not_affine_in_time_has_none() {
        for text in [
            "time*time",
            "1/time",
            "time/(1-1)",
            "time**2",
            "v(a)+time",
            "u(time)",
        ] {
            assert_eq!(affine_time(&tree(text)), None, "{text}");
        }
    }

    #[test]
    fn breakpoints_are_sorted_unique_and_need_a_slope() {
        assert_eq!(
            tape("u(time-2)+u(time-1)+uramp(time-2)", false).breakpoints,
            [1.0, 2.0]
        );
        // time - time has slope 0: nothing ever switches.
        assert!(tape("u(time-time+1)", false).breakpoints.is_empty());
    }

    #[test]
    fn only_a_square_becomes_sqr() {
        use OpCode::{Control, PowC, Sqr};
        assert_eq!(ops(&tape("v(a)**2", false)), [Control, Sqr]);
        assert_eq!(ops(&tape("v(a)**3", false)), [Control, PowC]);
        // sign(x)|x|^2 is not x^2.
        assert_eq!(ops(&tape("pwr(v(a), 2)", false)), [Control, OpCode::PwrC]);
        assert_eq!(ops(&tape("pwr(v(a), 2)", true)), [Control, Sqr]);
    }

    #[test]
    fn psa_turns_pwr_into_pow() {
        use OpCode::{Control, Pow, Pwr};
        assert_eq!(
            ops(&tape("pwr(v(a), v(b))", false)),
            [Control, Control, Pwr]
        );
        assert_eq!(ops(&tape("pwr(v(a), v(b))", true)), [Control, Control, Pow]);
    }

    #[test]
    fn equal_constants_and_controls_are_stored_once() {
        let t = tape("v(a)*3 + v(a,b)*3 + i(a)", false);
        assert_eq!(t.constants, [3.0]);
        // v(a), v(b) and i(a): a current is not the node of the same name.
        assert_eq!(t.controls.len(), 3);
        assert_eq!(t.controls[2].kind, ControlKind::Current);
        assert_eq!(tape("v(a)*3 + v(a)*4", false).constants, [3.0, 4.0]);
    }

    #[test]
    fn a_register_is_used_only_for_a_repeated_subtree() {
        assert_eq!(tape("(v(a)+1) * (v(a)+1)", false).registers, 1);
        let t = tape("(v(a)+1) * (v(a)+2)", false);
        assert_eq!(t.registers, 0);
        assert!(!ops(&t).contains(&OpCode::Store));
    }
}
