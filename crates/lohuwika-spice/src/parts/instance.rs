// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Parameter values and features of one part instance (library/SPEC.md sections 7 and 8).

use std::collections::{BTreeMap, BTreeSet};

use lohuwika_libformat::part::def::{ElementKind, ModelKind, ParamDef, PartDef, RawValue};
use lohuwika_libformat::part::fuse;
use lohuwika_libformat::util::fmt_g;

use super::library::{PartError, PartLibrary, Place};
use crate::netlist::{CardParam, PartCard};

/// Value given for a parameter.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Given {
    pub name: String,
    /// Text for words (`enum`, `string`, `true`) and messages.
    pub text: String,
    /// Number, else why it is none.
    pub value: Result<f64, String>,
}

impl Given {
    /// Value written in a part file. An expression is not a plain value: the caller
    /// evaluates it first.
    pub(crate) fn from_raw(name: &str, raw: &RawValue) -> Self {
        let (text, value) = match raw {
            RawValue::Number(v) => (fmt_g(*v), Ok(*v)),
            RawValue::Bool(b) => (b.to_string(), Ok(f64::from(u8::from(*b)))),
            RawValue::Text(t) | RawValue::Expr(t) => (t.clone(), Err("not a number".to_owned())),
        };
        Self {
            name: name.to_owned(),
            text,
            value,
        }
    }

    /// Number that expressions read for `p`: of an `enum` the place of the word in `choices`,
    /// from 0. `None` for other words.
    pub(crate) fn number(&self, p: &ParamDef) -> Option<f64> {
        if p.ty == "enum" {
            let is = |c: &String| c.eq_ignore_ascii_case(&self.text);
            return p.choices.iter().position(is).map(|k| k as f64);
        }
        self.value.as_ref().ok().copied()
    }
}

/// Values and switches of one instance.
#[derive(Debug, Default)]
pub(crate) struct Settings {
    /// Numeric parameters (booleans as 0 and 1, `enum` as in [`Given::number`]) without those of
    /// disabled features.
    pub params: BTreeMap<String, f64>,
    /// Parameters of disabled features: name -> feature.
    pub disabled: BTreeMap<String, String>,
    /// Enabled features.
    pub features: BTreeSet<String>,
    /// Parameters that were set but belong to a disabled feature.
    pub warnings: Vec<PartError>,
}

/// Features: part defaults, then the switches in order, then everything that is required.
fn features(
    def: &PartDef,
    switches: &[(String, bool)],
    place: &Place,
    errors: &mut Vec<PartError>,
) -> BTreeSet<String> {
    let mut on: BTreeSet<String> = def
        .features
        .iter()
        .filter(|f| f.default)
        .map(|f| f.name.clone())
        .collect();
    for (name, state) in switches {
        if !def.features.iter().any(|f| f.name == *name) {
            let text = format!("unknown feature '{name}' for part '{}'", def.id);
            errors.push(PartError::new("E0203", place, text));
        } else if *state {
            on.insert(name.clone());
        } else {
            on.remove(name);
        }
    }
    let mut todo: Vec<String> = on.iter().cloned().collect();
    while let Some(name) = todo.pop() {
        let required = def.features.iter().filter(|f| f.name == name);
        for r in required.flat_map(|f| &f.requires) {
            if on.insert(r.clone()) {
                todo.push(r.clone());
            }
        }
    }
    on
}

/// Parameter `name` of the part. A `primitive` part also accepts the name of the element
/// parameter that is mapped 1:1 to a part parameter (`r` for `resistance`).
pub(crate) fn find_param<'a>(def: &'a PartDef, name: &str) -> Option<&'a ParamDef> {
    if let Some(p) = def.param(name) {
        return Some(p);
    }
    if def.model.kind != ModelKind::Primitive {
        return None;
    }
    let element = def.model.elements.first()?;
    let (_, raw) = element.params.iter().find(|(k, _)| k == name)?;
    match raw {
        RawValue::Expr(e) => def.param(e.trim()),
        _ => None,
    }
}

/// A parameter of a part instance as a fit sees it (LoHuWiKa#013), see
/// [`PartLibrary::parameter`].
#[derive(Debug, Clone, PartialEq)]
pub struct PartParameter {
    /// Name in the part file.
    pub name: String,
    /// `real`, `integer`, `boolean`, `string` or `enum`.
    pub ty: String,
    /// `false`: fixed by the part.
    pub adjustable: bool,
    /// Value of the instance, else the default; `None`: no number.
    pub value: Option<f64>,
    /// Smallest allowed value.
    pub min: Option<f64>,
    /// Largest allowed value.
    pub max: Option<f64>,
}

impl PartLibrary {
    /// Parameter `name` of the instance `card`; `None`: the part or the parameter does not exist.
    ///
    /// ```
    /// use lohuwika_spice::netlist::{flatten_with_parts, read_spice_text, FlattenOptions, ReadOptions};
    /// use lohuwika_spice::parts::PartLibrary;
    /// let text = "t\nV1 a 0 5\nX1 a 0 generic_resistor resistance=1k\n.op\n";
    /// let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
    /// let mut net = flatten_with_parts(&deck, &FlattenOptions::default());
    /// let library = PartLibrary::load(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../../library")]).unwrap();
    /// let p = library.parameter(&net.parts[0], "resistance").unwrap();
    /// assert_eq!((p.value, p.adjustable), (Some(1e3), true));
    /// library.set_parameter(&mut net.parts[0], "resistance", 2e3);
    /// assert_eq!(library.parameter(&net.parts[0], "resistance").unwrap().value, Some(2e3));
    /// assert!(library.parameter(&net.parts[0], "nothing").is_none());
    /// ```
    #[must_use]
    pub fn parameter(&self, card: &PartCard, name: &str) -> Option<PartParameter> {
        let def = self.find(&card.part)?.def.as_ref()?;
        let p = find_param(def, name)?;
        let given = card.params.iter().rev();
        let mut given = given.filter(|g| is(def, &g.name, &p.name));
        let value = given.next().map_or_else(
            || Given::from_raw(&p.name, &p.default).value.ok(),
            |g| g.value.clone().ok(),
        );
        Some(PartParameter {
            name: p.name.clone(),
            ty: p.ty.clone(),
            adjustable: p.adjustable,
            value,
            min: p.min,
            max: p.max,
        })
    }

    /// Give the parameter `name` (as in the part file) of `card` a value; it takes the place of the
    /// one in the netlist.
    pub fn set_parameter(&self, card: &mut PartCard, name: &str, value: f64) {
        if let Some(def) = self.find(&card.part).and_then(|f| f.def.as_ref()) {
            card.params.retain(|g| !is(def, &g.name, name));
        }
        card.params.push(CardParam {
            name: name.to_owned(),
            text: fmt_g(value),
            value: Ok(value),
        });
    }
}

/// `given` on a card means the parameter `name` of the part.
pub(crate) fn is(def: &PartDef, given: &str, name: &str) -> bool {
    find_param(def, given).is_some_and(|p| p.name == name)
}

/// Checked number of parameter `p` from `given`; strings give `None`.
fn check(
    def: &PartDef,
    p: &ParamDef,
    given: &Given,
) -> Result<Option<f64>, (&'static str, String)> {
    let bad = |why: String| {
        let name = &given.name;
        let text = format!(
            "parameter '{name}' of part '{}': invalid value '{}': {why}",
            def.id, given.text
        );
        Err(("E0210", text))
    };
    match p.ty.as_str() {
        "string" => return Ok(None),
        "enum" => {
            return match given.number(p) {
                None => bad(format!("expected one of {}", p.choices.join(", "))),
                place => Ok(place),
            };
        }
        "boolean" => {
            return match (given.text.to_ascii_lowercase().as_str(), &given.value) {
                ("true", _) => Ok(Some(1.0)),
                ("false", _) => Ok(Some(0.0)),
                (_, Ok(v)) if *v == 0.0 || *v == 1.0 => Ok(Some(*v)),
                _ => bad("expected true or false".to_owned()),
            };
        }
        _ => {}
    }
    let v = match &given.value {
        Ok(v) if v.is_finite() => *v,
        Ok(_) => return bad("the number must be finite".to_owned()),
        Err(why) => return bad(why.clone()),
    };
    if p.ty == "integer" && v.fract() != 0.0 {
        return bad("expected a whole number".to_owned());
    }
    if p.min.is_some_and(|m| v < m) || p.max.is_some_and(|m| v > m) {
        let limit = |x: Option<f64>, none: &str| x.map_or_else(|| none.to_owned(), fmt_g);
        return Err((
            "E0202",
            format!(
                "parameter '{}' = {} outside [{}, {}]",
                given.name,
                fmt_g(v),
                limit(p.min, "-inf"),
                limit(p.max, "inf")
            ),
        ));
    }
    Ok(Some(v))
}

/// Values and switches of an instance of `def` at `place`.
pub(crate) fn settings(
    def: &PartDef,
    given: &[Given],
    switches: &[(String, bool)],
    place: &Place,
) -> Result<Settings, Vec<PartError>> {
    let mut errors = Vec::new();
    let mut s = Settings {
        features: features(def, switches, place, &mut errors),
        ..Settings::default()
    };
    let mut set: BTreeMap<&str, Option<f64>> = BTreeMap::new();
    for g in given {
        let Some(p) = find_param(def, &g.name) else {
            let text = format!("unknown parameter '{}' for part '{}'", g.name, def.id);
            errors.push(PartError::new("E0201", place, text));
            continue;
        };
        if !p.adjustable {
            let text = format!(
                "parameter '{}' of part '{}' is not adjustable",
                g.name, def.id
            );
            errors.push(PartError::new("E0050", place, text));
            continue;
        }
        match check(def, p, g) {
            Ok(v) => {
                if set.insert(p.name.as_str(), v).is_some() {
                    let text = format!("parameter '{}' of part '{}' given twice", p.name, def.id);
                    errors.push(PartError::new("E0210", place, text));
                }
            }
            Err((code, text)) => errors.push(PartError::new(code, place, text)),
        }
        if let Some(f) = p.feature.as_ref().filter(|f| !s.features.contains(*f)) {
            let text = format!(
                "parameter '{}' of part '{}' has no effect: feature '{f}' is off",
                g.name, def.id
            );
            s.warnings.push(PartError::new("", place, text));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let element = def.fuse.as_ref().map(|f| {
        let default = || {
            def.param(fuse::RATING)
                .and_then(|p| Given::from_raw("", &p.default).number(p))
        };
        let rating = set.get(fuse::RATING).copied().flatten().or_else(default);
        f.element(&def.id, rating.unwrap_or(0.0))
    });
    let element = match element.transpose() {
        Ok(e) => e,
        Err((code, text)) => return Err(vec![PartError::new(code, place, text)]),
    };
    for p in &def.params {
        if let Some(f) = p.feature.as_ref().filter(|f| !s.features.contains(*f)) {
            s.disabled.insert(p.name.clone(), f.clone());
            continue;
        }
        let value = match set.get(p.name.as_str()) {
            Some(v) => *v,
            None => Given::from_raw(&p.name, &p.default).number(p),
        };
        if let Some(v) = value {
            s.params.insert(p.name.clone(), v);
        }
    }
    // The row of the rating (LoHuWiKa#038), not the defaults of the parameters.
    if let Some(e) = element {
        for (name, v) in [("r_cold", e.r_cold), ("c_th", e.c_th), ("r_th", e.r_th)] {
            s.params.insert(name.to_owned(), v);
        }
    }
    Ok(s)
}

/// True when the element is an instance of another part.
pub(crate) fn is_part(kind: &ElementKind) -> bool {
    matches!(kind, ElementKind::Part { .. })
}

#[cfg(test)]
mod tests;
