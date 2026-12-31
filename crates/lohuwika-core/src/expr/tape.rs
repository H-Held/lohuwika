// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Flat tape: postfix code with a constant pool, control references, common subexpression
//! registers and time breakpoints. `lohuwika-spice` compiles formulas into it (LoHuWiKa#192).

use std::fmt;
use std::sync::Arc;

/// Curve of a part file as a function of one value, for [`OpCode::Curve`].
pub trait TapeCurve: fmt::Debug + Send + Sync {
    /// Value and slope at `x`.
    fn at(&self, x: f64) -> (f64, f64);
}

/// Maximum stack depth of a tape (fixed-size stack in [`evaluate`](super::evaluate)).
pub const TAPE_MAX_STACK: usize = 64;
/// Maximum number of common-subexpression registers of a tape.
pub const TAPE_MAX_REGISTERS: usize = 64;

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
#[derive(Clone, Debug, Default)]
pub struct Tape {
    /// Instructions in execution order.
    pub code: Vec<Instr>,
    /// Constant pool.
    pub constants: Vec<f64>,
    /// Curves of part files.
    pub curves: Vec<Arc<dyn TapeCurve>>,
    /// Controls in order of first appearance (unique).
    pub controls: Vec<ControlRef>,
    /// Sorted, unique times where the expression changes behaviour (`c` of `u(time-c)`,
    /// `time > c`, ...).
    pub breakpoints: Vec<f64>,
    /// Largest stack depth used by [`evaluate`](super::evaluate).
    pub max_stack: usize,
    /// Number of common-subexpression registers used.
    pub registers: usize,
}

/// Equal code, pools and counts; curves are equal when they are the same object.
impl PartialEq for Tape {
    fn eq(&self, o: &Self) -> bool {
        let same_curves = self.curves.len() == o.curves.len()
            && self
                .curves
                .iter()
                .zip(&o.curves)
                .all(|(a, b)| std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b)));
        self.code == o.code
            && self.constants == o.constants
            && same_curves
            && self.controls == o.controls
            && self.breakpoints == o.breakpoints
            && self.max_stack == o.max_stack
            && self.registers == o.registers
    }
}

impl Tape {
    /// Control names in the form the circuit expects: nodes by name, time as `#T`,
    /// currents as `i(<device>)` (the caller maps them to `#I<n>`).
    ///
    /// ```
    /// use lohuwika_core::expr::{ControlKind, ControlRef, Tape};
    /// let control = |kind, name: &str| ControlRef { kind, name: name.to_owned() };
    /// let t = Tape {
    ///     controls: vec![control(ControlKind::Time, ""), control(ControlKind::Node, "a")],
    ///     ..Tape::default()
    /// };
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
    /// `Ok` when [`evaluate`](super::evaluate) can run the tape: every operand index lies in
    /// its pool, the stack never runs empty or above [`TAPE_MAX_STACK`], no register beyond
    /// [`TAPE_MAX_REGISTERS`], and exactly one value is left.
    ///
    /// ```
    /// use lohuwika_core::expr::{Instr, OpCode, Tape};
    /// let mut t = Tape { constants: vec![2.0], ..Tape::default() };
    /// t.code.push(Instr { op: OpCode::Const, arg: 0 });
    /// assert!(t.check().is_ok());
    /// t.code.push(Instr { op: OpCode::Add, arg: 0 });
    /// assert_eq!(t.check().unwrap_err(), "instruction 1 (Add) needs 2 values, has 1");
    /// ```
    ///
    /// # Errors
    /// The first fault found, as text.
    pub fn check(&self) -> Result<(), String> {
        let mut depth = 0_usize;
        for (k, i) in self.code.iter().enumerate() {
            let arg = i.arg as usize;
            let pool = match i.op {
                OpCode::Const | OpCode::PowC | OpCode::PwrC => {
                    Some(("constant", self.constants.len()))
                }
                OpCode::Control => Some(("control", self.controls.len())),
                OpCode::Load | OpCode::Store => {
                    Some(("register", self.registers.min(TAPE_MAX_REGISTERS)))
                }
                OpCode::Curve => Some(("curve", self.curves.len())),
                _ => None,
            };
            if let Some((name, len)) = pool {
                if arg >= len {
                    return Err(format!(
                        "instruction {k} ({:?}) reads {name} {arg}, the tape has {len}",
                        i.op
                    ));
                }
            }
            let (needs, gives) = i.op.stack();
            if depth < needs {
                return Err(format!(
                    "instruction {k} ({:?}) needs {needs} values, has {depth}",
                    i.op
                ));
            }
            depth = depth - needs + gives;
            if depth > TAPE_MAX_STACK {
                return Err(format!(
                    "instruction {k} ({:?}): stack above {TAPE_MAX_STACK}",
                    i.op
                ));
            }
        }
        if depth != 1 {
            return Err(format!("the tape leaves {depth} values, not 1"));
        }
        Ok(())
    }
}

impl OpCode {
    /// Values an instruction takes from the stack and puts back.
    #[must_use]
    pub fn stack(self) -> (usize, usize) {
        match self {
            Self::Const | Self::Control | Self::Load => (0, 1),
            Self::Store => (1, 1),
            Self::Add
            | Self::Sub
            | Self::Mul
            | Self::Div
            | Self::Lt
            | Self::Le
            | Self::Gt
            | Self::Ge
            | Self::Eq
            | Self::Ne
            | Self::And
            | Self::Or
            | Self::Pow
            | Self::Pwr
            | Self::Min
            | Self::Max => (2, 1),
            Self::Select | Self::Limit => (3, 1),
            _ => (1, 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ins(op: OpCode, arg: u32) -> Instr {
        Instr { op, arg }
    }

    #[derive(Debug)]
    struct Line;
    impl TapeCurve for Line {
        fn at(&self, x: f64) -> (f64, f64) {
            (x, 1.0)
        }
    }

    #[test]
    fn an_operand_index_at_the_pool_length_is_refused() {
        let mut t = Tape {
            constants: vec![1.0, 2.0],
            code: vec![ins(OpCode::Const, 1)],
            ..Tape::default()
        };
        assert_eq!(t.check(), Ok(()));
        t.code = vec![ins(OpCode::Const, 2)];
        assert_eq!(
            t.check().expect_err("refused"),
            "instruction 0 (Const) reads constant 2, the tape has 2"
        );
        t.code = vec![ins(OpCode::Const, 0), ins(OpCode::PowC, 2)];
        assert_eq!(
            t.check().expect_err("refused"),
            "instruction 1 (PowC) reads constant 2, the tape has 2"
        );
        t.code = vec![ins(OpCode::Const, 0), ins(OpCode::Curve, 0)];
        assert_eq!(
            t.check().expect_err("refused"),
            "instruction 1 (Curve) reads curve 0, the tape has 0"
        );
        t.curves.push(Arc::new(Line));
        assert_eq!(t.check(), Ok(()));
    }

    #[test]
    fn registers_end_at_the_declared_and_at_the_fixed_number() {
        let mut t = Tape {
            constants: vec![1.0],
            registers: 1,
            ..Tape::default()
        };
        t.code = vec![ins(OpCode::Const, 0), ins(OpCode::Store, 0)];
        assert_eq!(t.check(), Ok(()));
        t.code = vec![ins(OpCode::Const, 0), ins(OpCode::Store, 1)];
        assert_eq!(
            t.check().expect_err("refused"),
            "instruction 1 (Store) reads register 1, the tape has 1"
        );
        // A declared count above TAPE_MAX_REGISTERS (64) does not widen the array.
        t.registers = 100;
        t.code = vec![ins(OpCode::Const, 0), ins(OpCode::Store, 64)];
        assert_eq!(
            t.check().expect_err("refused"),
            "instruction 1 (Store) reads register 64, the tape has 64"
        );
    }

    #[test]
    fn a_stack_of_exactly_the_maximum_is_accepted() {
        let mut code = vec![ins(OpCode::Const, 0); TAPE_MAX_STACK];
        code.extend(vec![ins(OpCode::Add, 0); TAPE_MAX_STACK - 1]);
        let t = Tape {
            code,
            constants: vec![1.0],
            ..Tape::default()
        };
        assert_eq!(t.check(), Ok(()));
    }

    #[test]
    fn a_tape_that_leaves_two_values_is_refused() {
        let t = Tape {
            code: vec![ins(OpCode::Const, 0), ins(OpCode::Const, 0)],
            constants: vec![1.0],
            ..Tape::default()
        };
        assert_eq!(
            t.check().expect_err("refused"),
            "the tape leaves 2 values, not 1"
        );
    }

    #[test]
    fn a_current_control_is_named_i_of_the_device() {
        let t = Tape {
            controls: vec![ControlRef {
                kind: ControlKind::Current,
                name: "V1".into(),
            }],
            ..Tape::default()
        };
        assert_eq!(t.control_names(), ["i(V1)"]);
    }

    #[test]
    fn tapes_are_equal_only_with_the_same_curve_object() {
        let curve: Arc<dyn TapeCurve> = Arc::new(Line);
        let with = |c: &Arc<dyn TapeCurve>| Tape {
            curves: vec![c.clone()],
            ..Tape::default()
        };
        assert_eq!(with(&curve), with(&curve));
        assert_ne!(with(&curve), with(&(Arc::new(Line) as Arc<dyn TapeCurve>)));
        assert_ne!(with(&curve), Tape::default());
    }
}
