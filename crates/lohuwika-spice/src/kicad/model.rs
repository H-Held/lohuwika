// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Netlist element of one symbol. First match wins: 1. `[kicad.parts]` of the project file,
//! 2. the `Sim.*` fields, 3. R, C and L from `Value`.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::{Component as PathPart, Path, PathBuf};

use super::project::PartEntry;
use super::value::spice_value;
use super::{KicadError, Result};

/// One symbol with all its units.
#[derive(Debug, Clone)]
pub(crate) struct Component {
    pub reference: String,
    pub value: String,
    pub fields: BTreeMap<String, String>,
    /// Symbol pin number -> netlist node.
    pub pins: BTreeMap<String, String>,
}

/// What a symbol becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    pub line: String,
    pub models: Vec<String>,
    pub include: Option<String>,
}

/// Where the paths of `Sim.Library` start and where the netlist goes.
pub(crate) struct Places<'a> {
    pub project: &'a Path,
    pub output: Option<&'a Path>,
}

/// `1 < 2 < 10 < A1`.
pub(crate) fn natural(a: &str, b: &str) -> Ordering {
    let num = |s: &str| s.parse::<u64>().ok();
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => {
            let split = |s: &str| {
                let k = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len());
                let (head, tail) = s.split_at(k);
                (head.to_owned(), tail.parse::<u64>().ok(), s.to_owned())
            };
            split(a).cmp(&split(b))
        }
    }
}

fn invalid(reference: &str, why: String) -> KicadError {
    KicadError::new("E1497", format!("{reference}: {why}"))
}

/// Element name: the reference when it starts with the letter, else letter + reference.
fn name(letter: char, reference: &str) -> String {
    if reference
        .chars()
        .next()
        .is_some_and(|c| c.eq_ignore_ascii_case(&letter))
    {
        reference.to_owned()
    } else {
        format!("{letter}{reference}")
    }
}

/// `key=value key2="a b"` of `Sim.Params`.
fn params(reference: &str, text: &str) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let Some(eq) = rest.find('=') else {
            return Err(invalid(
                reference,
                format!("Sim.Params '{text}': expected name=value"),
            ));
        };
        let key = rest[..eq].trim();
        if key.is_empty() || key.contains(char::is_whitespace) {
            return Err(invalid(
                reference,
                format!("Sim.Params '{text}': expected name=value"),
            ));
        }
        let after = rest[eq + 1..].trim_start();
        let (value, next) = if let Some(q) = after.strip_prefix('"') {
            let Some(end) = q.find('"') else {
                return Err(invalid(
                    reference,
                    format!("Sim.Params '{text}': quote not closed"),
                ));
            };
            (&q[..end], &q[end + 1..])
        } else {
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            (&after[..end], &after[end..])
        };
        out.push((key.to_ascii_lowercase(), value.to_owned()));
        rest = next.trim_start();
    }
    Ok(out)
}

fn param<'a>(list: &'a [(String, String)], key: &str) -> Option<&'a str> {
    list.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// Model pin names of the built-in devices, per position, with their other spellings.
fn model_pins(device: &str) -> &'static [&'static [&'static str]] {
    match device {
        "R" | "C" | "L" | "V" | "I" => &[&["+", "p", "pos"], &["-", "n", "neg"]],
        "D" => &[&["A", "+", "anode"], &["K", "-", "cathode"]],
        "NPN" | "PNP" => &[&["C"], &["B"], &["E"], &["S"]],
        "NMOS" | "PMOS" => &[&["D"], &["G"], &["S"], &["B"]],
        "E" | "G" => &[
            &["+", "out+"],
            &["-", "out-"],
            &["C+", "in+"],
            &["C-", "in-"],
        ],
        _ => &[],
    }
}

/// Nodes in model pin order. `names[k]`: spellings of model pin k (empty: names unknown, only
/// numbers). Without `Sim.Pins`: symbol pins in number order.
fn ordered(c: &Component, sim_pins: Option<&str>, names: &[Vec<String>]) -> Result<Vec<String>> {
    let Some(text) = sim_pins.filter(|t| !t.trim().is_empty()) else {
        let mut keys: Vec<&String> = c.pins.keys().collect();
        keys.sort_by(|a, b| natural(a, b));
        return Ok(keys.iter().map(|k| c.pins[*k].clone()).collect());
    };
    let mut map: Vec<(String, String)> = Vec::new();
    for word in text.split_whitespace() {
        let Some((pin, model)) = word.split_once('=') else {
            return Err(invalid(
                &c.reference,
                format!("Sim.Pins '{text}': expected pin=model pin"),
            ));
        };
        if !c.pins.contains_key(pin) {
            return Err(invalid(
                &c.reference,
                format!("Sim.Pins names pin '{pin}', the symbol has no such pin"),
            ));
        }
        map.push((pin.to_owned(), model.to_owned()));
    }
    let position = |model: &str| -> Option<usize> {
        if let Ok(k) = model.parse::<usize>() {
            return k.checked_sub(1);
        }
        names
            .iter()
            .position(|n| n.iter().any(|s| s.eq_ignore_ascii_case(model)))
    };
    let mut slots: BTreeMap<usize, String> = BTreeMap::new();
    for (pin, model) in &map {
        let Some(k) = position(model) else {
            return Err(invalid(
                &c.reference,
                format!("Sim.Pins names model pin '{model}', the model has no such pin"),
            ));
        };
        slots.insert(k, c.pins[pin].clone());
    }
    let count = slots.keys().next_back().map_or(0, |k| k + 1);
    let mut out = Vec::new();
    for k in 0..count {
        match slots.get(&k) {
            Some(n) => out.push(n.clone()),
            None => {
                let shown = names
                    .get(k)
                    .and_then(|n| n.first().cloned())
                    .unwrap_or_else(|| (k + 1).to_string());
                return Err(invalid(
                    &c.reference,
                    format!("Sim.Pins has no pin for model pin '{shown}'"),
                ));
            }
        }
    }
    Ok(out)
}

fn parts(p: &Path) -> Vec<PathPart<'_>> {
    p.components()
        .filter(|c| !matches!(c, PathPart::CurDir))
        .collect()
}

/// Path of `file` as seen from folder `from`; `file` itself when there is no relative way.
fn relative(file: &Path, from: &Path) -> PathBuf {
    let (f, d) = (parts(file), parts(from));
    if f.iter().chain(&d).any(|c| matches!(c, PathPart::ParentDir))
        || file.is_absolute() != from.is_absolute()
    {
        return file.to_owned();
    }
    let same = f.iter().zip(&d).take_while(|(a, b)| a == b).count();
    let mut out = PathBuf::new();
    for _ in same..d.len() {
        out.push("..");
    }
    for c in &f[same..] {
        out.push(c.as_os_str());
    }
    out
}

/// Ports of `.subckt <name>` in the library file.
fn subckt_ports(reference: &str, file: &Path, model: &str) -> Result<Vec<String>> {
    let text = std::fs::read(file).map_err(|e| {
        invalid(
            reference,
            format!("cannot read Sim.Library '{}': {e}", file.display()),
        )
    })?;
    let text = String::from_utf8_lossy(&text);
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() >= 2
            && words[0].eq_ignore_ascii_case(".subckt")
            && words[1].eq_ignore_ascii_case(model)
        {
            return Ok(words[2..]
                .iter()
                .take_while(|w| !w.contains('=') && !w.eq_ignore_ascii_case("params:"))
                .map(|w| (*w).to_owned())
                .collect());
        }
    }
    Ok(Vec::new())
}

/// Device of a symbol with `Sim.*` fields but without `Sim.Device`: from the reference.
fn device_of(c: &Component, f: &dyn Fn(&str) -> Option<String>) -> Result<String> {
    if let Some(d) = f("Sim.Device") {
        return Ok(d.to_ascii_uppercase());
    }
    if f("Sim.Library").is_some() {
        return Ok("SUBCKT".to_owned());
    }
    let prefix: String = c
        .reference
        .chars()
        .take_while(|ch| ch.is_ascii_alphabetic())
        .collect::<String>()
        .to_ascii_uppercase();
    match prefix.as_str() {
        "R" | "C" | "L" | "V" | "I" | "D" => Ok(prefix),
        _ => Err(invalid(
            &c.reference,
            "Sim.* fields without Sim.Device".to_owned(),
        )),
    }
}

fn source(c: &Component, kind: &str, p: &[(String, String)]) -> Result<String> {
    let get = |k: &str| param(p, k);
    let list = |keys: &[&str]| -> String {
        let last = keys
            .iter()
            .rposition(|k| get(k).is_some())
            .map_or(0, |k| k + 1);
        keys[..last]
            .iter()
            .map(|k| get(k).unwrap_or("0"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut wave = match kind {
        "" | "DC" => format!("DC {}", get("dc").unwrap_or("0")),
        "SIN" => {
            if get("ampl").is_none() || get("f").is_none() {
                return Err(invalid(
                    &c.reference,
                    "Sim.Type SIN needs ampl and f in Sim.Params".to_owned(),
                ));
            }
            // `ampl` and `f` are given, so a missing `dc` is written as 0.
            format!(
                "SIN({})",
                list(&["dc", "ampl", "f", "td", "theta", "phase"])
            )
        }
        "PULSE" => format!(
            "PULSE({})",
            list(&["y1", "y2", "td", "tr", "tf", "tw", "per"])
        ),
        "PWL" => match get("pwl") {
            Some(points) => format!("PWL({points})"),
            None => {
                return Err(invalid(
                    &c.reference,
                    "Sim.Type PWL needs pwl in Sim.Params".to_owned(),
                ))
            }
        },
        other => {
            return Err(invalid(
                &c.reference,
                format!("Sim.Type '{other}' of a source is not supported"),
            ))
        }
    };
    if let Some(ac) = get("ac") {
        wave.push_str(&format!(" AC {ac}"));
    }
    Ok(wave)
}

fn needs(c: &Component, device: &str, nodes: &[String], ok: &[usize]) -> Result<()> {
    if ok.contains(&nodes.len()) {
        return Ok(());
    }
    let want: Vec<String> = ok.iter().map(usize::to_string).collect();
    Err(invalid(
        &c.reference,
        format!(
            "{} pins, Sim.Device {device} needs {}",
            nodes.len(),
            want.join(" or ")
        ),
    ))
}

fn from_sim(c: &Component, places: &Places<'_>) -> Result<Element> {
    let f = |k: &str| {
        c.fields
            .get(k)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    let device = device_of(c, &f)?;
    let known = [
        "R", "C", "L", "V", "I", "D", "NPN", "PNP", "NMOS", "PMOS", "E", "G", "SUBCKT",
    ];
    if !known.contains(&device.as_str()) {
        return Err(invalid(
            &c.reference,
            format!("Sim.Device '{device}' is not supported"),
        ));
    }
    let kind = f("Sim.Type").unwrap_or_default().to_ascii_uppercase();
    let p = params(&c.reference, &f("Sim.Params").unwrap_or_default())?;
    let sim_pins = f("Sim.Pins");
    let library = f("Sim.Library");
    let model_name = f("Sim.Name");
    let mut include = None;
    let mut ports: Vec<Vec<String>> = model_pins(&device)
        .iter()
        .map(|n| n.iter().map(|s| (*s).to_owned()).collect())
        .collect();
    if let Some(lib) = &library {
        let file = places.project.join(lib.replace('\\', "/"));
        let shown = match places.output {
            Some(out) => relative(&file, out.parent().unwrap_or(Path::new(""))),
            None => file.clone(),
        };
        include = Some(format!(".include \"{}\"", shown.display()));
        if model_name.is_none() {
            return Err(invalid(
                &c.reference,
                "Sim.Library without Sim.Name".to_owned(),
            ));
        }
        if device == "SUBCKT" {
            if let Some(m) = &model_name {
                ports = subckt_ports(&c.reference, &file, m)?
                    .into_iter()
                    .map(|n| vec![n])
                    .collect();
            }
        }
    }
    let nodes = ordered(c, sim_pins.as_deref(), &ports)?;
    let join = |nodes: &[String]| nodes.join(" ");
    let mut models = Vec::new();
    let mut model_of = |letter: &str, c: &Component| -> String {
        if let Some(m) = &model_name {
            return m.clone();
        }
        let m = format!("__{}", c.reference);
        let body: Vec<String> = p.iter().map(|(k, v)| format!("{k}={v}")).collect();
        models.push(if body.is_empty() {
            format!(".model {m} {letter}")
        } else {
            format!(".model {m} {letter}({})", body.join(" "))
        });
        m
    };
    let line = match device.as_str() {
        "R" | "C" | "L" => {
            needs(c, &device, &nodes, &[2])?;
            if !kind.is_empty() && kind != "=" {
                return Err(invalid(
                    &c.reference,
                    format!("Sim.Type '{kind}' of {device} is not supported"),
                ));
            }
            let key = device.to_ascii_lowercase();
            let v = match param(&p, &key) {
                Some(v) => v.to_owned(),
                None => {
                    spice_value(&c.value, key.chars().next().unwrap_or('r')).ok_or_else(|| {
                        invalid(
                            &c.reference,
                            format!(
                                "no {key}= in Sim.Params and Value '{}' is no number",
                                c.value
                            ),
                        )
                    })?
                }
            };
            let letter = device.chars().next().unwrap_or('R');
            format!("{} {} {v}", name(letter, &c.reference), join(&nodes))
        }
        "V" | "I" => {
            needs(c, &device, &nodes, &[2])?;
            let letter = device.chars().next().unwrap_or('V');
            let wave = source(c, &kind, &p)?;
            format!("{} {} {wave}", name(letter, &c.reference), join(&nodes))
        }
        "D" => {
            needs(c, &device, &nodes, &[2])?;
            if !kind.is_empty() {
                return Err(invalid(
                    &c.reference,
                    format!("Sim.Type '{kind}' of D is not supported"),
                ));
            }
            let m = model_of("D", c);
            format!("{} {} {m}", name('D', &c.reference), join(&nodes))
        }
        "NPN" | "PNP" => {
            needs(c, &device, &nodes, &[3, 4])?;
            if !kind.is_empty() && kind != "GUMMELPOON" {
                return Err(invalid(
                    &c.reference,
                    format!("Sim.Type '{kind}' of {device} is not supported"),
                ));
            }
            let m = model_of(&device, c);
            format!("{} {} {m}", name('Q', &c.reference), join(&nodes))
        }
        "NMOS" | "PMOS" => {
            needs(c, &device, &nodes, &[3, 4])?;
            if !kind.is_empty() && kind != "MOS1" {
                return Err(invalid(
                    &c.reference,
                    format!("Sim.Type '{kind}' of {device} is not supported"),
                ));
            }
            let mut n = nodes.clone();
            if n.len() == 3 {
                n.push(n[2].clone());
            }
            let m = model_of(&device, c);
            format!("{} {} {m}", name('M', &c.reference), join(&n))
        }
        "E" | "G" => {
            needs(c, &device, &nodes, &[4])?;
            let Some(gain) = param(&p, "gain") else {
                return Err(invalid(
                    &c.reference,
                    format!("Sim.Device {device} needs gain in Sim.Params"),
                ));
            };
            let letter = device.chars().next().unwrap_or('E');
            format!("{} {} {gain}", name(letter, &c.reference), join(&nodes))
        }
        "SUBCKT" => {
            let Some(m) = &model_name else {
                return Err(invalid(
                    &c.reference,
                    "Sim.Device SUBCKT needs Sim.Name".to_owned(),
                ));
            };
            if library.is_none() {
                return Err(invalid(
                    &c.reference,
                    "Sim.Device SUBCKT needs Sim.Library".to_owned(),
                ));
            }
            let extra: Vec<String> = p.iter().map(|(k, v)| format!(" {k}={v}")).collect();
            format!(
                "{} {} {m}{}",
                name('X', &c.reference),
                join(&nodes),
                extra.concat()
            )
        }
        other => {
            return Err(invalid(
                &c.reference,
                format!("Sim.Device '{other}' is not supported"),
            ));
        }
    };
    Ok(Element {
        line,
        models,
        include,
    })
}

fn from_project(c: &Component, e: &PartEntry) -> Result<Element> {
    let nodes = match &e.pins {
        None => ordered(c, None, &[])?,
        Some(list) => list
            .iter()
            .map(|pin| {
                c.pins.get(pin).cloned().ok_or_else(|| {
                    invalid(
                        &c.reference,
                        format!(
                            "[kicad.parts]: pins names pin '{pin}', the symbol has no such pin"
                        ),
                    )
                })
            })
            .collect::<Result<_>>()?,
    };
    let extra: Vec<String> = e.params.iter().map(|(k, v)| format!(" {k}={v}")).collect();
    Ok(Element {
        line: format!(
            "{} {} {}{}",
            name('X', &c.reference),
            nodes.join(" "),
            e.part,
            extra.concat()
        ),
        models: Vec::new(),
        include: None,
    })
}

const SIM_FIELDS: [&str; 6] = [
    "Sim.Device",
    "Sim.Type",
    "Sim.Params",
    "Sim.Library",
    "Sim.Name",
    "Sim.Pins",
];

/// Element of `c`, `None` when no rule gives a model.
pub(crate) fn element(
    c: &Component,
    entry: Option<&PartEntry>,
    places: &Places<'_>,
) -> Result<Option<Element>> {
    if let Some(e) = entry {
        return from_project(c, e).map(Some);
    }
    let has_sim = SIM_FIELDS
        .iter()
        .any(|k| c.fields.get(*k).is_some_and(|v| !v.trim().is_empty()));
    if has_sim {
        return from_sim(c, places).map(Some);
    }
    let prefix: String = c
        .reference
        .chars()
        .take_while(|ch| ch.is_ascii_alphabetic())
        .collect();
    let kind = prefix.to_ascii_lowercase();
    if c.pins.len() == 2 && matches!(kind.as_str(), "r" | "c" | "l") {
        let k = kind.chars().next().unwrap_or('r');
        if let Some(v) = spice_value(&c.value, k) {
            let nodes = ordered(c, None, &[])?;
            let letter = k.to_ascii_uppercase();
            return Ok(Some(Element {
                line: format!("{} {} {v}", name(letter, &c.reference), nodes.join(" ")),
                models: Vec::new(),
                include: None,
            }));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comp(
        reference: &str,
        value: &str,
        fields: &[(&str, &str)],
        pins: &[(&str, &str)],
    ) -> Component {
        Component {
            reference: reference.to_owned(),
            value: value.to_owned(),
            fields: fields
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect(),
            pins: pins
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect(),
        }
    }

    fn line(c: &Component) -> Result<String> {
        let places = Places {
            project: Path::new("p"),
            output: None,
        };
        Ok(element(c, None, &places)?
            .map(|e| e.line)
            .unwrap_or_default())
    }

    #[test]
    fn natural_pin_order() {
        let mut v = vec!["10", "2", "1", "A2", "A10", "B"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["1", "2", "10", "A2", "A10", "B"]);
    }

    #[test]
    fn sim_fields_of_devices() {
        let two = [("1", "a"), ("2", "b")];
        let d = comp(
            "D1",
            "D",
            &[
                ("Sim.Device", "D"),
                ("Sim.Pins", "1=K 2=A"),
                ("Sim.Params", "is=1e-14 n=2"),
            ],
            &two,
        );
        let places = Places {
            project: Path::new("p"),
            output: None,
        };
        let e = element(&d, None, &places).ok().flatten();
        assert_eq!(e.as_ref().map(|e| e.line.as_str()), Some("D1 b a __D1"));
        assert_eq!(
            e.map(|e| e.models),
            Some(vec![".model __D1 D(is=1e-14 n=2)".to_owned()])
        );
        let v = comp(
            "V1",
            "x",
            &[
                ("Sim.Device", "V"),
                ("Sim.Type", "SIN"),
                ("Sim.Params", "ampl=1 f=1k ac=1"),
            ],
            &two,
        );
        assert_eq!(line(&v).ok().as_deref(), Some("V1 a b SIN(0 1 1k) AC 1"));
        let p = comp(
            "V2",
            "x",
            &[
                ("Sim.Device", "V"),
                ("Sim.Type", "PULSE"),
                ("Sim.Params", "y1=0 y2=5 tr=1u"),
            ],
            &two,
        );
        assert_eq!(line(&p).ok().as_deref(), Some("V2 a b PULSE(0 5 0 1u)"));
        let r = comp(
            "R1",
            "10k",
            &[("Sim.Device", "R"), ("Sim.Params", "r=\"2k\"")],
            &two,
        );
        assert_eq!(line(&r).ok().as_deref(), Some("R1 a b 2k"));
        let q = comp(
            "T1",
            "BC",
            &[
                ("Sim.Device", "NPN"),
                ("Sim.Pins", "1=B 2=C 3=E"),
                ("Sim.Name", "bc"),
            ],
            &[("1", "b"), ("2", "c"), ("3", "e")],
        );
        assert_eq!(line(&q).ok().as_deref(), Some("QT1 c b e bc"));
    }

    #[test]
    fn broken_sim_fields() {
        let two = [("1", "a"), ("2", "b")];
        let cases = [
            (
                vec![("Sim.Device", "Z")],
                "R1: Sim.Device 'Z' is not supported",
            ),
            (
                vec![("Sim.Device", "D"), ("Sim.Pins", "1=K 3=A")],
                "R1: Sim.Pins names pin '3', the symbol has no such pin",
            ),
            (
                vec![("Sim.Device", "D"), ("Sim.Pins", "1=K 2=X")],
                "R1: Sim.Pins names model pin 'X', the model has no such pin",
            ),
            (
                vec![("Sim.Device", "D"), ("Sim.Pins", "2=K")],
                "R1: Sim.Pins has no pin for model pin 'A'",
            ),
            (
                vec![("Sim.Device", "V"), ("Sim.Type", "EXP")],
                "R1: Sim.Type 'EXP' of a source is not supported",
            ),
            (
                vec![("Sim.Params", "r")],
                "R1: Sim.Params 'r': expected name=value",
            ),
            (
                vec![("Sim.Device", "NPN")],
                "R1: 2 pins, Sim.Device NPN needs 3 or 4",
            ),
            (
                vec![("Sim.Library", "x.lib")],
                "R1: Sim.Library without Sim.Name",
            ),
        ];
        for (fields, want) in cases {
            let c = comp("R1", "1k", &fields, &two);
            assert_eq!(line(&c).map_err(|e| e.message), Err(want.to_owned()));
        }
    }

    #[test]
    fn value_only_for_r_c_l_with_two_pins() {
        let two = [("1", "a"), ("2", "b")];
        assert_eq!(
            line(&comp("C3", "4u7", &[], &two)).ok().as_deref(),
            Some("C3 a b 4.7u")
        );
        assert_eq!(line(&comp("U1", "1k", &[], &two)).ok().as_deref(), Some(""));
        assert_eq!(
            line(&comp("R1", "1k", &[], &[("1", "a")])).ok().as_deref(),
            Some("")
        );
        assert_eq!(
            line(&comp("RV1", "1k", &[], &two)).ok().as_deref(),
            Some("")
        );
    }

    #[test]
    fn relative_paths() {
        assert_eq!(
            relative(Path::new("p/lib/x.lib"), Path::new("out")),
            PathBuf::from("../p/lib/x.lib")
        );
        assert_eq!(
            relative(Path::new("p/x.lib"), Path::new("p")),
            PathBuf::from("x.lib")
        );
        assert_eq!(
            relative(Path::new("../x.lib"), Path::new("a")),
            PathBuf::from("../x.lib")
        );
    }

    fn message(fields: &[(&str, &str)], pins: usize) -> std::result::Result<String, String> {
        let all = [("1", "a"), ("2", "b"), ("3", "c"), ("4", "d")];
        line(&comp("U1", "x", fields, &all[..pins])).map_err(|e| e.message)
    }

    #[test]
    fn a_sine_or_pwl_source_needs_its_values() {
        let source = |kind: &str, params: &str| {
            let fields = [
                ("Sim.Device", "V"),
                ("Sim.Type", kind),
                ("Sim.Params", params),
            ];
            message(&fields, 2)
        };
        let sine = "U1: Sim.Type SIN needs ampl and f in Sim.Params";
        for params in ["", "ampl=1", "f=1k"] {
            assert_eq!(source("SIN", params), Err(sine.to_owned()), "{params}");
        }
        assert!(source("SIN", "ampl=1 f=1k").is_ok());
        let pwl = "U1: Sim.Type PWL needs pwl in Sim.Params";
        assert_eq!(source("PWL", ""), Err(pwl.to_owned()));
        assert_eq!(
            source("PWL", "pwl=\"0 0 1 1\""),
            Ok("VU1 a b PWL(0 0 1 1)".to_owned())
        );
    }

    #[test]
    fn a_controlled_source_needs_a_gain() {
        for device in ["E", "G"] {
            let fields = [("Sim.Device", device)];
            let want = format!("U1: Sim.Device {device} needs gain in Sim.Params");
            assert_eq!(message(&fields, 4), Err(want), "{device}");
            let fields = [("Sim.Device", device), ("Sim.Params", "gain=2")];
            let want = format!("{device}U1 a b c d 2");
            assert_eq!(message(&fields, 4), Ok(want), "{device}");
        }
    }

    #[test]
    fn a_subcircuit_needs_its_name_and_its_library() {
        let device = ("Sim.Device", "SUBCKT");
        let want = "U1: Sim.Device SUBCKT needs Sim.Name";
        assert_eq!(message(&[device], 2), Err(want.to_owned()));
        let want = "U1: Sim.Device SUBCKT needs Sim.Library";
        assert_eq!(
            message(&[device, ("Sim.Name", "amp")], 2),
            Err(want.to_owned())
        );
    }
}
