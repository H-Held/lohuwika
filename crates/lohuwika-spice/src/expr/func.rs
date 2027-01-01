// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Functions known to the expression language (ngspice B-source names).

use lohuwika_core::expr::OpCode;

/// Function table entry.
pub(crate) struct FuncInfo {
    pub(crate) name: &'static str,
    pub(crate) arity: usize,
    pub(crate) op: OpCode,
}

/// All supported functions. `log` is the natural logarithm, as in ngspice.
pub(crate) const FUNCS: &[FuncInfo] = &[
    FuncInfo {
        name: "min",
        arity: 2,
        op: OpCode::Min,
    },
    FuncInfo {
        name: "max",
        arity: 2,
        op: OpCode::Max,
    },
    FuncInfo {
        name: "abs",
        arity: 1,
        op: OpCode::Abs,
    },
    FuncInfo {
        name: "sqrt",
        arity: 1,
        op: OpCode::Sqrt,
    },
    FuncInfo {
        name: "exp",
        arity: 1,
        op: OpCode::Exp,
    },
    FuncInfo {
        name: "ln",
        arity: 1,
        op: OpCode::Ln,
    },
    FuncInfo {
        name: "log",
        arity: 1,
        op: OpCode::Ln,
    },
    FuncInfo {
        name: "log10",
        arity: 1,
        op: OpCode::Log10,
    },
    FuncInfo {
        name: "tanh",
        arity: 1,
        op: OpCode::Tanh,
    },
    FuncInfo {
        name: "pow",
        arity: 2,
        op: OpCode::Pow,
    },
    FuncInfo {
        name: "pwr",
        arity: 2,
        op: OpCode::Pwr,
    },
    FuncInfo {
        name: "u",
        arity: 1,
        op: OpCode::Step,
    },
    FuncInfo {
        name: "sin",
        arity: 1,
        op: OpCode::Sin,
    },
    FuncInfo {
        name: "cos",
        arity: 1,
        op: OpCode::Cos,
    },
    FuncInfo {
        name: "tan",
        arity: 1,
        op: OpCode::Tan,
    },
    FuncInfo {
        name: "atan",
        arity: 1,
        op: OpCode::Atan,
    },
    FuncInfo {
        name: "sinh",
        arity: 1,
        op: OpCode::Sinh,
    },
    FuncInfo {
        name: "cosh",
        arity: 1,
        op: OpCode::Cosh,
    },
    FuncInfo {
        name: "sgn",
        arity: 1,
        op: OpCode::Sgn,
    },
    FuncInfo {
        name: "uramp",
        arity: 1,
        op: OpCode::Uramp,
    },
    FuncInfo {
        name: "floor",
        arity: 1,
        op: OpCode::Floor,
    },
    FuncInfo {
        name: "ceil",
        arity: 1,
        op: OpCode::Ceil,
    },
    FuncInfo {
        name: "limit",
        arity: 3,
        op: OpCode::Limit,
    },
];

/// Look up a function by its lower-case name.
pub(crate) fn find_func(name: &str) -> Option<&'static FuncInfo> {
    FUNCS.iter().find(|f| f.name == name)
}

/// Names of all supported functions, in table order.
///
/// ```
/// assert!(lohuwika_spice::expr::known_functions().contains(&"limit"));
/// ```
pub fn known_functions() -> Vec<&'static str> {
    FUNCS.iter().map(|f| f.name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_is_the_natural_logarithm_and_log10_is_not() {
        assert_eq!(find_func("log").map(|f| f.op), Some(OpCode::Ln));
        assert_eq!(find_func("log10").map(|f| f.op), Some(OpCode::Log10));
    }

    #[test]
    fn only_exact_lower_case_names_are_found() {
        assert_eq!(find_func("limit").map(|f| f.arity), Some(3));
        for name in ["LIMIT", "lim", "limits", "ddt", ""] {
            assert!(find_func(name).is_none(), "{name}");
        }
    }
}
