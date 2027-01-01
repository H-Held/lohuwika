// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Expressions of part files (library/SPEC.md section 15) as trees of [`crate::expr`].
//!
//! The netlist parser does not fit: here `^` associates to the right, `==` binds weaker
//! than `<`, names are case sensitive, and `if`, `round`, `asin`, `acos`, `atan2`, `temp`
//! and `min`/`max` with more than two arguments exist. Names are replaced while parsing,
//! so the tree needs no resolve step; folding, tapes and gradients are the shared ones.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;

use lohuwika_libformat::part::def::PartDef;

use super::machine::Names;
use crate::expr::{fold, node, number, parse_spice_number, CurveTable, ExprKind, ExprPtr};
use crate::import::Celsius;

/// Deepest nesting of parentheses, calls and signs.
const MAX_NESTING: usize = 200;
/// Lower limit of `1 - x^2` in `asin` and `acos`. Far below 2^-53, so it changes no value inside of
/// -1 to 1, and small enough that `atan(x / sqrt(ASIN_FLOOR))` rounds to pi/2.
const ASIN_FLOOR: f64 = 1e-40;

/// What `I(name)` stands for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Current {
    /// Current of the meter with this name.
    Meter(String),
    /// The element is switched off: no current.
    Off,
}

/// Names an expression can use.
#[derive(Debug, Default, Clone)]
pub(crate) struct Scope {
    /// Numeric parameters.
    pub params: BTreeMap<String, f64>,
    /// Parameters of disabled features: name -> feature.
    pub disabled: BTreeMap<String, String>,
    /// Signals: name -> net.
    pub signals: BTreeMap<String, String>,
    /// Nodes: name -> net.
    pub nodes: BTreeMap<String, String>,
    /// Nodes that are a pin of the instance: name -> number in [`crate::pins::Pins`].
    pub pins: BTreeMap<String, usize>,
    /// Pins and elements for `I()`.
    pub currents: BTreeMap<String, Current>,
    /// Names of the state machine.
    pub machine: Option<Names>,
    /// Curves by name.
    pub curves: BTreeMap<String, Arc<CurveTable>>,
    /// Circuit temperature, the value of `temp`.
    pub temperature: Celsius,
    /// An expression has read `temp`.
    pub temp_read: Cell<bool>,
}

impl Scope {
    /// Meter of the element or source `name`, when an expression reads its current. The meters
    /// of pins are items of their own.
    pub(crate) fn own_meter(&self, def: &PartDef, name: &String) -> Option<String> {
        match self.currents.get(name) {
            Some(Current::Meter(m)) if !def.pins.contains(name) => Some(m.clone()),
            _ => None,
        }
    }

    /// Per node the pin of the instance that it is.
    pub(crate) fn pins_of(&self, nodes: &[String]) -> Vec<Option<usize>> {
        nodes.iter().map(|n| self.pins.get(n).copied()).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Op(&'static str),
    End,
}

const OPS: [&str; 23] = [
    "||", "&&", "==", "!=", "<=", ">=", "**", "<", ">", "+", "-", "*", "/", "^", "!", "?", ":",
    "(", ")", ",", "{", "}", "=",
];

fn lex(text: &str) -> Result<Vec<Tok>, String> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let start = i;
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == b'.' {
            while i < b.len()
                && (b[i].is_ascii_alphanumeric()
                    || b[i] == b'.'
                    || (matches!(b[i], b'+' | b'-')
                        && matches!(b[i - 1], b'e' | b'E')
                        && b.get(i + 1).is_some_and(u8::is_ascii_digit)))
            {
                i += 1;
            }
            let t = &text[start..i];
            out.push(Tok::Num(
                parse_spice_number(t).ok_or_else(|| format!("invalid number '{t}'"))?,
            ));
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Tok::Ident(text[start..i].to_owned()));
        } else if let Some(op) = OPS.iter().find(|op| text[i..].starts_with(**op)) {
            i += op.len();
            out.push(Tok::Op(op));
        } else {
            return Err("unexpected character".to_owned());
        }
    }
    out.push(Tok::End);
    Ok(out)
}

fn call(name: &str, args: Vec<ExprPtr>) -> ExprPtr {
    node(ExprKind::Call(name.to_owned()), args)
}

/// `a op b`.
pub(crate) fn bin(op: &'static str, a: ExprPtr, b: ExprPtr) -> ExprPtr {
    node(ExprKind::Binary(op), vec![a, b])
}

/// Voltage of the net `a`, against `b` if given.
pub(crate) fn voltage(a: &str, b: Option<&str>) -> ExprPtr {
    let kind = ExprKind::Voltage {
        name: a.to_owned(),
        name2: b.map(str::to_owned),
    };
    node(kind, Vec::new())
}

fn select(c: ExprPtr, a: ExprPtr, b: ExprPtr) -> ExprPtr {
    node(ExprKind::Ternary, vec![c, a, b])
}

/// Functions the tape does not know, written with known ones.
fn desugar(name: &str, mut a: Vec<ExprPtr>) -> ExprPtr {
    let num = number;
    match (name, a.len()) {
        ("if", 3) => node(ExprKind::Ternary, a),
        ("min" | "max", n) if n > 2 => {
            let mut it = a.into_iter();
            let first = it.next().unwrap_or_else(|| num(0.0));
            it.fold(first, |x, y| call(name, vec![x, y]))
        }
        ("round", 1) => {
            // Half away from zero, as C round().
            let x = a.remove(0);
            let up = call(
                "floor",
                vec![bin("+", call("abs", vec![x.clone()]), num(0.5))],
            );
            bin("*", call("sgn", vec![x]), up)
        }
        ("asin" | "acos", 1) => {
            let x = a.remove(0);
            // atan2(x, sqrt(1 - x^2)) without its other quadrants. The lower limit counts only
            // from |x| = 1 on: pi/2 with a finite derivative (LoHuWiKa#275).
            let square = bin("-", num(1.0), bin("*", x.clone(), x.clone()));
            let root = call("sqrt", vec![call("max", vec![square, num(ASIN_FLOOR)])]);
            let asin = call("atan", vec![bin("/", x, root)]);
            if name == "asin" {
                asin
            } else {
                bin("-", num(std::f64::consts::FRAC_PI_2), asin)
            }
        }
        ("atan2", 2) => {
            let x = a.remove(1);
            let y = a.remove(0);
            let pi = std::f64::consts::PI;
            let zero = || num(0.0);
            let base = call("atan", vec![bin("/", y.clone(), x.clone())]);
            let left = select(
                bin(">=", y.clone(), zero()),
                bin("+", base.clone(), num(pi)),
                bin("-", base.clone(), num(pi)),
            );
            let axis = select(
                bin(">", y.clone(), zero()),
                num(pi / 2.0),
                select(bin("<", y, zero()), num(-pi / 2.0), zero()),
            );
            select(
                bin(">", x.clone(), zero()),
                base,
                select(bin("<", x, zero()), left, axis),
            )
        }
        _ => call(name, a),
    }
}

/// Binary levels, loosest first.
const LEVELS: [&[&str]; 6] = [
    &["||"],
    &["&&"],
    &["==", "!="],
    &["<", "<=", ">", ">="],
    &["+", "-"],
    &["*", "/"],
];

struct Parser<'a> {
    toks: Vec<Tok>,
    at: usize,
    depth: usize,
    scope: &'a Scope,
}

type Parsed = Result<ExprPtr, String>;

impl Parser<'_> {
    fn op(&self) -> Option<&'static str> {
        match self.toks.get(self.at) {
            Some(Tok::Op(o)) => Some(o),
            _ => None,
        }
    }

    fn eat(&mut self, op: &str) -> bool {
        let hit = self.op() == Some(op);
        self.at += usize::from(hit);
        hit
    }

    fn expect(&mut self, op: &str) -> Result<(), String> {
        if self.eat(op) {
            Ok(())
        } else {
            Err(format!("'{op}' expected"))
        }
    }

    /// `c ? a : b`, the top level.
    fn ternary(&mut self) -> Parsed {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err("expression nested too deeply".to_owned());
        }
        let c = self.level(0)?;
        let r = if self.eat("?") {
            let a = self.ternary()?;
            self.expect(":")?;
            select(c, a, self.ternary()?)
        } else {
            c
        };
        self.depth -= 1;
        Ok(r)
    }

    fn level(&mut self, k: usize) -> Parsed {
        let Some(ops) = LEVELS.get(k) else {
            return self.unary();
        };
        let mut l = self.level(k + 1)?;
        while let Some(op) = self.op().filter(|o| ops.contains(o)) {
            self.at += 1;
            l = bin(op, l, self.level(k + 1)?);
        }
        Ok(l)
    }

    fn unary(&mut self) -> Parsed {
        let Some(op) = self.op().filter(|o| ["-", "+", "!"].contains(o)) else {
            return self.power();
        };
        self.at += 1;
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err("expression nested too deeply".to_owned());
        }
        let x = self.unary()?;
        self.depth -= 1;
        Ok(node(ExprKind::Unary(op), vec![x]))
    }

    /// Right associative; the exponent may have a sign.
    fn power(&mut self) -> Parsed {
        let base = self.primary()?;
        if self.eat("^") || self.eat("**") {
            return Ok(bin("**", base, self.unary()?));
        }
        Ok(base)
    }

    fn ident(&mut self) -> Result<String, String> {
        let t = self.toks.get(self.at).cloned();
        self.at += 1;
        match t {
            Some(Tok::Ident(n)) => Ok(n),
            Some(Tok::Num(v)) => Ok(format!("{v}")),
            _ => Err("name expected".to_owned()),
        }
    }

    fn net(&mut self) -> Result<String, String> {
        let n = self.ident()?;
        self.scope
            .nodes
            .get(&n)
            .cloned()
            .ok_or_else(|| format!("unknown node '{n}'"))
    }

    fn primary(&mut self) -> Parsed {
        let t = self.toks.get(self.at).cloned().unwrap_or(Tok::End);
        self.at += 1;
        match t {
            Tok::Num(v) => Ok(number(v)),
            Tok::Op("(") => {
                let e = self.ternary()?;
                self.expect(")")?;
                Ok(e)
            }
            Tok::Ident(n) if self.eat("(") => self.call(&n),
            Tok::Ident(n) => self.name(&n),
            _ => Err("operand expected".to_owned()),
        }
    }

    fn call(&mut self, name: &str) -> Parsed {
        match name {
            "V" => {
                let name = self.net()?;
                let name2 = if self.eat(",") {
                    Some(self.net()?)
                } else {
                    None
                };
                self.expect(")")?;
                Ok(node(ExprKind::Voltage { name, name2 }, Vec::new()))
            }
            "I" => {
                let n = self.ident()?;
                self.expect(")")?;
                match self.scope.currents.get(&n) {
                    Some(Current::Meter(m)) => Ok(node(ExprKind::Current(m.clone()), Vec::new())),
                    Some(Current::Off) => Ok(number(0.0)),
                    None => Err(format!("unknown pin or element '{n}' in I()")),
                }
            }
            "in_state" => {
                let state = self.ident()?;
                self.expect(")")?;
                let machine = self.scope.machine.as_ref();
                machine
                    .ok_or("in_state() needs a state machine")?
                    .in_state(&state)
            }
            _ => {
                let mut args = Vec::new();
                if !self.eat(")") {
                    loop {
                        args.push(self.ternary()?);
                        if !self.eat(",") {
                            break;
                        }
                    }
                    self.expect(")")?;
                }
                if let Some(c) = self.scope.curves.get(name) {
                    if args.len() != 1 {
                        let n = args.len();
                        return Err(format!("curve '{name}' takes 1 argument, got {n}"));
                    }
                    return Ok(node(ExprKind::Curve(Arc::clone(c)), args));
                }
                Ok(desugar(name, args))
            }
        }
    }

    fn name(&self, n: &str) -> Parsed {
        let s = self.scope;
        if let Some(v) = s.params.get(n) {
            return Ok(number(*v));
        }
        if let Some(net) = s.signals.get(n) {
            let name = net.clone();
            return Ok(node(ExprKind::Voltage { name, name2: None }, Vec::new()));
        }
        if let Some(e) = s.machine.as_ref().and_then(|m| m.name(n)) {
            return Ok(e);
        }
        if let Some(f) = s.disabled.get(n) {
            return Err(format!("parameter '{n}' needs the feature '{f}'"));
        }
        match n {
            "time" => Ok(node(ExprKind::Time, Vec::new())),
            "temp" => {
                s.temp_read.set(true);
                Ok(number(s.temperature.0))
            }
            "pi" => Ok(number(std::f64::consts::PI)),
            _ => Err(format!("unknown name '{n}'")),
        }
    }
}

/// Parse and fold `text` with the names of `scope`.
pub(crate) fn parse(text: &str, scope: &Scope) -> Parsed {
    let mut p = Parser {
        toks: lex(text)?,
        at: 0,
        depth: 0,
        scope,
    };
    let e = p.ternary()?;
    if p.toks.get(p.at) != Some(&Tok::End) {
        return Err("unexpected text after the expression".to_owned());
    }
    fold(&e).map_err(|e| e.message().to_owned())
}

/// Value of an expression that must not depend on `time`, `V()` or `I()`.
pub(crate) fn constant(text: &str, scope: &Scope) -> Result<f64, String> {
    match parse(text, scope)?.kind {
        ExprKind::Number(v) => Ok(v),
        _ => Err("the value must not depend on time, V() or I()".to_owned()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use lohuwika_core::dual::make_variable;
    use lohuwika_libformat::part::def::{CurveDef, Extrapolation, Interpolation};

    use super::*;
    use crate::expr::{compile, evaluate, CompileOptions};
    use std::ops::Add;
    use std::time::Instant;

    fn value(text: &str) -> f64 {
        constant(text, &Scope::default()).unwrap()
    }

    #[test]
    fn precedence_follows_the_spec() {
        assert_eq!(value("2^3^2"), 512.0);
        assert_eq!(value("2**-1"), 0.5);
        assert_eq!(value("-2^2"), -4.0);
        assert_eq!(value("1 == 0 < 1"), 1.0);
        assert_eq!(value("1 + 2 * 3 - 4 / 2"), 5.0);
        assert_eq!(value("0 || 1 && 0 ? 1 : 2"), 2.0);
        assert_eq!(value("!0 + 1"), 2.0);
    }

    #[test]
    fn numbers_and_names() {
        assert_eq!(value("4.7k"), 4700.0);
        assert_eq!(value("1e-3 + 2E+1"), 20.001);
        assert_eq!(value("10meg"), 10e6);
        assert_eq!(value("temp"), 27.0);
        assert!((value("pi") - std::f64::consts::PI).abs() < 1e-15);
    }

    #[test]
    fn functions_missing_in_the_netlist_language() {
        assert_eq!(value("min(3, 1, 2)"), 1.0);
        assert_eq!(value("max(3, 1, 7, 2)"), 7.0);
        assert_eq!(value("if(0, 1, 2)"), 2.0);
        assert_eq!(value("round(2.5)"), 3.0);
        assert_eq!(value("round(-2.5)"), -3.0);
        for x in [-1.0, -0.3, 0.0, 0.7, 1.0f64] {
            assert!((value(&format!("asin({x})")) - x.asin()).abs() < 1e-15);
            assert!((value(&format!("acos({x})")) - x.acos()).abs() < 1e-15);
        }
        for (y, x) in [(1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (-1.0, 1.0)] {
            for (y, x) in [(y, x), (y, 0.0), (0.0, x)] {
                let got = value(&format!("atan2({y}, {x})"));
                assert!((got - f64::atan2(y, x)).abs() < 1e-15, "{y} {x}: {got}");
            }
        }
    }

    #[test]
    fn errors_name_the_problem() {
        let mut s = Scope::default();
        s.disabled.insert("esr".into(), "esr_f".into());
        let droop = CurveTable::new(CurveDef {
            name: "droop".into(),
            x: vec![0.0, 2.0],
            y: vec![4.0, 8.0],
            x_unit: "V".into(),
            interpolation: Interpolation::Linear,
            extrapolation: Extrapolation::Clamp,
        });
        s.curves.insert("droop".into(), Arc::new(droop));
        assert_eq!(constant("droop(1) + 1", &s), Ok(7.0));
        for (text, want) in [
            ("foo", "unknown name 'foo'"),
            ("V(x)", "unknown node 'x'"),
            ("I(x)", "unknown pin or element 'x' in I()"),
            ("esr", "parameter 'esr' needs the feature 'esr_f'"),
            ("droop(1, 2)", "curve 'droop' takes 1 argument, got 2"),
            ("time", "the value must not depend on time, V() or I()"),
            ("1 +", "operand expected"),
            ("(1", "')' expected"),
            ("1 2", "unexpected text after the expression"),
            ("1k2", "invalid number '1k2'"),
        ] {
            assert_eq!(constant(text, &s).unwrap_err(), want, "{text}");
        }
        let deep = "(".repeat(100_000);
        assert_eq!(
            constant(&deep, &s).unwrap_err(),
            "expression nested too deeply"
        );
        assert_eq!(
            constant(&"-".repeat(100_000), &s).unwrap_err(),
            "expression nested too deeply"
        );
    }

    /// Scope with the node `a`.
    fn with_node() -> Scope {
        let mut s = Scope::default();
        s.nodes.insert("a".into(), "a".into());
        s
    }

    /// `depth` times `head`, then `V(a)`, then `depth` times `tail`.
    fn nested(head: &str, tail: &str, depth: usize) -> String {
        format!("{}V(a){}", head.repeat(depth), tail.repeat(depth))
    }

    /// Value of `text` at `V(a) = volts` through the tape.
    fn at(text: &str, volts: f64) -> Result<f64, String> {
        let e = parse(text, &with_node())?;
        let tape = compile(&e, &CompileOptions::default()).map_err(|e| e.message().to_owned())?;
        Ok(evaluate::<f64>(&tape, &[volts]))
    }

    /// Value and derivative of `text` at `V(a) = volts`.
    fn slope_at(text: &str, volts: f64) -> (f64, f64) {
        let tape = compile(
            &parse(text, &with_node()).unwrap(),
            &CompileOptions::default(),
        )
        .unwrap();
        let r = evaluate(&tape, &[make_variable::<1>(volts, 0)]);
        (r.v, r.d[0])
    }

    /// LoHuWiKa#275: at 1 and -1 and outside, the derivative was not a number.
    #[test]
    fn asin_and_acos_are_finite_at_the_ends() {
        let (half, pi) = (std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
        let above = 1.0 + f64::EPSILON;
        for (x, asin, acos) in [
            (1.0, half, 0.0),
            (-1.0, -half, pi),
            (above, half, 0.0),
            (-above, -half, pi),
            (2.0, half, 0.0),
            (-1e6, -half, pi),
        ] {
            for (text, want) in [
                ("asin(V(a))", asin),
                ("acos(V(a))", acos),
                ("asin(max(min(V(a), 1), -1))", asin),
                ("acos(max(min(V(a), 1), -1))", acos),
            ] {
                let (v, d) = slope_at(text, x);
                assert_eq!(v, want, "{text} at {x}");
                assert!(d.abs() < 1e-15, "{text} at {x}: derivative {d}");
            }
        }
    }

    /// The values and derivatives inside are the ones of the plain formula, bit by bit.
    #[test]
    fn asin_and_acos_inside_are_unchanged() {
        let below = 1.0 - f64::EPSILON / 2.0;
        let formula = "atan(V(a) / sqrt(1 - V(a) * V(a)))";
        for x in [0.0, 1e-9, 0.5, 0.999, 1.0 - 1e-12, below] {
            for x in [x, -x] {
                let bits = |(v, d): (f64, f64)| (v.to_bits(), d.to_bits());
                let want = slope_at(formula, x);
                assert_eq!(bits(slope_at("asin(V(a))", x)), bits(want), "{x}");
                assert!((want.0 - x.asin()).abs() < 1e-9 && want.1.is_finite());
                let want = slope_at(&format!("{} - {formula}", std::f64::consts::FRAC_PI_2), x);
                assert_eq!(bits(slope_at("acos(V(a))", x)), bits(want), "{x}");
                assert!((want.0 - x.acos()).abs() < 1e-9);
            }
        }
    }

    /// LoHuWiKa#261: the time must not double with every level. Without the fix this test
    /// does not end.
    #[test]
    fn deep_nesting_is_fast() {
        let start = Instant::now();
        assert_eq!(at(&nested("round(", ")", 100), 2.4), Ok(2.0));
        assert_eq!(at(&nested("round(", ")", 100), -2.5), Ok(-3.0));
        let mut want = 0.7;
        for _ in 0..50 {
            want = lohuwika_math::atan(want);
        }
        let got = at(&nested("atan2(", ", 1)", 50), 0.7).unwrap();
        assert!((got - want).abs() < 1e-12, "{got} {want}");
        let mut want: f64 = 0.7;
        for _ in 0..50 {
            want = lohuwika_math::atan(want / 2.0 / (1.0 - want * want / 4.0).sqrt());
        }
        let got = at(&nested("asin(", " / 2)", 50), 0.7).unwrap();
        assert!((got - want).abs() < 1e-12, "{got} {want}");
        // Constant arguments and the comparison of two trees.
        assert_eq!(
            value(&"round(".repeat(100).add("2.4").add(&")".repeat(100))),
            2.0
        );
        let text = nested("round(", ")", 100);
        let trees = [&text, &text, &text.replace("V(a)", "V(a, a)")]
            .map(|t| parse(t, &with_node()).unwrap());
        assert!(trees[0] == trees[1] && trees[0] != trees[2]);
        assert!(start.elapsed().as_secs_f64() < 2.0, "{:?}", start.elapsed());
    }

    /// More values at once than there are registers: right, or refused in bounded time.
    #[test]
    fn more_shared_values_than_registers() {
        let level = |k: usize| format!("atan2(V(a) + {k}, V(a) * {k} + ");
        let text = |depth: usize| {
            let head: String = (1..=depth).map(level).collect();
            format!("{head}V(a){}", ")".repeat(depth))
        };
        let mut want = 0.7;
        for k in (1..=30).rev() {
            let k = f64::from(k);
            want = lohuwika_math::atan((0.7 + k) / (0.7 * k + want));
        }
        let got = at(&text(30), 0.7).unwrap();
        assert!((got - want).abs() < 1e-12, "{got} {want}");
        let y = "atan2(".repeat(100) + "V(a)" + &", V(a) + 1)".repeat(100);
        let start = Instant::now();
        let refused = at(&y, 0.7).unwrap_err();
        assert!(
            refused.starts_with("expression nested too deeply ("),
            "{refused}"
        );
        assert!(start.elapsed().as_secs_f64() < 2.0, "{:?}", start.elapsed());
    }

    #[test]
    fn in_state_needs_a_state_machine() {
        let got = parse("in_state(on)", &Scope::default()).map(|_| ());
        assert_eq!(got, Err("in_state() needs a state machine".to_owned()));
    }
}
