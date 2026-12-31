// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Unit tests of the values and features of an instance.

use lohuwika_libformat::part::def::{ElementDef, FeatureDef, ModelDef, NodeList, PartDef};
use lohuwika_libformat::toml::Pos;

use super::*;

fn param(name: &str, ty: &str, default: RawValue) -> ParamDef {
    ParamDef {
        name: name.to_owned(),
        ty: ty.to_owned(),
        unit: "1".to_owned(),
        default,
        min: None,
        max: None,
        adjustable: true,
        choices: Vec::new(),
        feature: None,
    }
}

fn feature(name: &str, default: bool, requires: &[&str]) -> FeatureDef {
    FeatureDef {
        name: name.to_owned(),
        default,
        requires: requires.iter().map(|r| (*r).to_owned()).collect(),
    }
}

fn part(params: Vec<ParamDef>, features: Vec<FeatureDef>) -> PartDef {
    PartDef {
        id: "p".to_owned(),
        display: String::new(),
        pos: Pos { line: 1, col: 1 },
        pins: Vec::new(),
        params,
        features,
        curves: Vec::new(),
        model: ModelDef {
            kind: ModelKind::Primitive,
            internal_nodes: Vec::new(),
            elements: Vec::new(),
            signals: Vec::new(),
            outputs: Vec::new(),
            branches: Vec::new(),
            state_machine: None,
            noise: None,
        },
        tests: Vec::new(),
        power: None,
        ratings: None,
        limits: Vec::new(),
        registers: None,
        drives: Vec::new(),
        coupling: None,
        inductor: None,
        fuse: None,
    }
}

fn given(name: &str, raw: RawValue) -> Given {
    Given::from_raw(name, &raw)
}

fn checked(p: &ParamDef, raw: RawValue) -> Result<Option<f64>, (&'static str, String)> {
    check(&part(Vec::new(), Vec::new()), p, &given("a", raw))
}

fn word(w: &str) -> RawValue {
    RawValue::Text(w.to_owned())
}

#[test]
fn a_boolean_takes_words_and_exactly_zero_or_one() {
    let p = param("a", "boolean", RawValue::Bool(false));
    for (raw, want) in [
        (word("TRUE"), 1.0),
        (word("False"), 0.0),
        (RawValue::Number(1.0), 1.0),
        (RawValue::Number(0.0), 0.0),
        (RawValue::Bool(true), 1.0),
    ] {
        assert_eq!(checked(&p, raw.clone()), Ok(Some(want)), "{raw:?}");
    }
    let (code, text) = checked(&p, RawValue::Number(2.0)).expect_err("2");
    assert_eq!(code, "E0210");
    assert_eq!(
        text,
        "parameter 'a' of part 'p': invalid value '2': expected true or false"
    );
}

#[test]
fn an_enum_reads_as_the_place_of_its_word() {
    let mut p = param("a", "enum", word("lin"));
    p.choices = vec!["lin".to_owned(), "log".to_owned()];
    assert_eq!(checked(&p, word("LOG")), Ok(Some(1.0)));
    let (_, text) = checked(&p, word("exp")).expect_err("exp");
    assert!(
        text.ends_with("invalid value 'exp': expected one of lin, log"),
        "{text}"
    );
}

#[test]
fn a_number_may_reach_both_ends_of_its_range_but_not_pass_them() {
    let mut p = param("a", "integer", RawValue::Number(2.0));
    (p.min, p.max) = (Some(1.0), Some(3.0));
    for v in [1.0, 3.0] {
        assert_eq!(checked(&p, RawValue::Number(v)), Ok(Some(v)));
    }
    for v in [0.0, 4.0] {
        let (code, text) = checked(&p, RawValue::Number(v)).expect_err("outside");
        assert_eq!(code, "E0202");
        assert_eq!(text, format!("parameter 'a' = {v} outside [1, 3]"));
    }
    let (_, text) = checked(&p, RawValue::Number(1.5)).expect_err("fraction");
    assert!(text.ends_with("expected a whole number"), "{text}");
}

#[test]
fn an_infinite_number_is_refused_and_a_string_has_no_number() {
    let p = param("a", "real", RawValue::Number(0.0));
    let (_, text) = checked(&p, RawValue::Number(f64::INFINITY)).expect_err("inf");
    assert!(text.ends_with("the number must be finite"), "{text}");
    let p = param("a", "string", word("x"));
    assert_eq!(checked(&p, word("anything")), Ok(None));
}

#[test]
fn features_follow_the_switches_and_pull_in_what_they_require() {
    let def = part(
        Vec::new(),
        vec![
            feature("a", true, &[]),
            feature("b", false, &["c"]),
            feature("c", false, &["d"]),
            feature("d", false, &["b"]),
        ],
    );
    let on = |switches: &[(&str, bool)]| {
        let switches: Vec<(String, bool)> =
            switches.iter().map(|&(n, s)| (n.to_owned(), s)).collect();
        let s = settings(&def, &[], &switches, &Place::default()).expect("valid");
        s.features.into_iter().collect::<Vec<_>>().join(" ")
    };
    assert_eq!(on(&[]), "a");
    assert_eq!(on(&[("a", false)]), "");
    // The chain b -> c -> d -> b ends.
    assert_eq!(on(&[("b", true), ("a", false)]), "b c d");
    // A required feature stays on against its own switch.
    assert_eq!(on(&[("b", true), ("c", false)]), "a b c d");
}

#[test]
fn a_parameter_of_a_disabled_feature_is_removed_with_a_warning() {
    let mut gated = param("g", "real", RawValue::Number(5.0));
    gated.feature = Some("f".to_owned());
    let def = part(vec![gated], vec![feature("f", false, &[])]);
    let set = [given("g", RawValue::Number(7.0))];
    let s = settings(&def, &set, &[], &Place::default()).expect("valid");
    assert!(s.params.is_empty());
    assert_eq!(s.disabled["g"], "f");
    assert_eq!(
        s.warnings[0].message,
        "parameter 'g' of part 'p' has no effect: feature 'f' is off"
    );
    let on = [("f".to_owned(), true)];
    let s = settings(&def, &set, &on, &Place::default()).expect("valid");
    assert_eq!((s.params["g"], s.warnings.len()), (7.0, 0));
}

#[test]
fn the_element_name_of_a_parameter_works_only_on_a_primitive_part() {
    let mut def = part(
        vec![param("resistance", "real", RawValue::Number(1.0))],
        Vec::new(),
    );
    def.model.elements.push(ElementDef {
        name: String::new(),
        kind: ElementKind::Primitive {
            letter: "R".to_owned(),
            polarity: String::new(),
        },
        nodes: NodeList::Ordered(Vec::new()),
        params: vec![("r".to_owned(), RawValue::Expr(" resistance ".to_owned()))],
        texts: Vec::new(),
        feature: None,
        short: false,
        pos: Pos { line: 1, col: 1 },
    });
    assert!(is(&def, "r", "resistance"));
    assert!(!is(&def, "c", "resistance"));
    def.model.kind = ModelKind::Subcircuit;
    assert!(!is(&def, "r", "resistance"));
}
