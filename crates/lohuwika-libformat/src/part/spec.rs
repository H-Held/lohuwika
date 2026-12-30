// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Fixed vocabularies of the part format (SPEC sections 4-11).

/// Values of `format_version` the validator reads.
pub const FORMAT_VERSIONS: &[&str] = &["0.1", "0.2"];

/// Licences accepted for part data.
pub const ACCEPTED_PART_LICENSES: &[&str] = &["CC-BY-4.0", "CC0-1.0"];

/// Licences accepted for converted SPICE models.
pub const OPEN_MODEL_LICENSES: &[&str] = &[
    "CC0-1.0",
    "CC-BY-4.0",
    "MIT",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "Apache-2.0",
    "Zlib",
];

/// Quality levels of a part.
pub const QUALITIES: &[&str] = &["draft", "datasheet", "measured", "vendor-verified"];

/// Kinds of a source (`[part.source] kind`).
pub const SOURCE_KINDS: &[&str] = &[
    "datasheet",
    "application_note",
    "standard",
    "measurement",
    "spice_model",
    "textbook",
    "estimate",
];

/// Pin roles.
pub const ROLES: &[&str] = &[
    "power",
    "ground",
    "input",
    "output",
    "bidirectional",
    "analog",
];

/// Effects of a value outside `[[limits]]`.
pub const LIMIT_EFFECTS: &[&str] = &["damage", "malfunction"];

/// Output drivers.
pub const DRIVERS: &[&str] = &["push_pull", "open_drain", "tristate"];

/// Parameter types.
pub const PARAM_TYPES: &[&str] = &["real", "integer", "boolean", "string", "enum"];

/// Built-in models with registers (LoHuWiKa#098).
pub const REGISTER_MODELS: &[&str] = &["power_monitor_20bit"];

/// Model kinds.
pub const MODEL_KINDS: &[&str] = &[
    "primitive",
    "subcircuit",
    "behavioral",
    "load",
    "noise_source",
];

/// One parameter of a primitive element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrimParam {
    pub name: &'static str,
    pub unit: &'static str,
    pub required: bool,
}

/// A primitive element of a `[model]` with `kind = "primitive"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrimSpec {
    pub element: &'static str,
    pub what: &'static str,
    pub nmin: usize,
    pub nmax: usize,
    pub node_names: &'static str,
    pub params: &'static [PrimParam],
    pub polarities: &'static [&'static str],
}

const fn p(name: &'static str, unit: &'static str) -> PrimParam {
    PrimParam {
        name,
        unit,
        required: false,
    }
}

const fn preq(name: &'static str, unit: &'static str) -> PrimParam {
    PrimParam {
        name,
        unit,
        required: true,
    }
}

const R_PARAMS: &[PrimParam] = &[preq("r", "Ohm"), p("tc1", "1/K"), p("tc2", "1/K^2")];
const C_PARAMS: &[PrimParam] = &[preq("c", "F"), p("ic", "V")];
const L_PARAMS: &[PrimParam] = &[preq("l", "H"), p("ic", "A")];
const D_PARAMS: &[PrimParam] = &[
    p("is", "A"),
    p("n", "1"),
    p("rs", "Ohm"),
    p("bv", "V"),
    p("ibv", "A"),
    p("nbv", "1"),
    p("cjo", "F"),
    p("vj", "V"),
    p("m", "1"),
    p("tt", "s"),
    p("eg", "V"),
    p("xti", "1"),
];
const Q_PARAMS: &[PrimParam] = &[
    p("is", "A"),
    p("bf", "1"),
    p("br", "1"),
    p("nf", "1"),
    p("nr", "1"),
    p("vaf", "V"),
    p("var", "V"),
    p("ikf", "A"),
    p("ikr", "A"),
    p("ise", "A"),
    p("ne", "1"),
    p("rb", "Ohm"),
    p("re", "Ohm"),
    p("rc", "Ohm"),
    p("cje", "F"),
    p("vje", "V"),
    p("mje", "1"),
    p("cjc", "F"),
    p("vjc", "V"),
    p("mjc", "1"),
    p("tf", "s"),
    p("tr", "s"),
];
const M_PARAMS: &[PrimParam] = &[
    p("vto", "V"),
    p("kp", "A/V^2"),
    p("lambda", "1/V"),
    p("gamma", "sqrt(V)"),
    p("phi", "V"),
    p("rd", "Ohm"),
    p("rs", "Ohm"),
    p("cgso", "F"),
    p("cgdo", "F"),
    p("cbd", "F"),
    p("cbs", "F"),
    p("w", "m"),
    p("l", "m"),
    p("is", "A"),
];
const SW_PARAMS: &[PrimParam] = &[
    p("ron", "Ohm"),
    p("roff", "Ohm"),
    p("vt", "V"),
    p("vh", "V"),
];
const V_PARAMS: &[PrimParam] = &[p("dc", "V")];
const I_PARAMS: &[PrimParam] = &[p("dc", "A")];
const E_PARAMS: &[PrimParam] = &[preq("gain", "1")];
const G_PARAMS: &[PrimParam] = &[preq("gm", "S")];
const NONE: &[PrimParam] = &[];
const NO_POL: &[&str] = &[];

/// All primitive elements, in table order.
pub const PRIM_SPECS: &[PrimSpec] = &[
    PrimSpec {
        element: "R",
        what: "resistor",
        nmin: 2,
        nmax: 2,
        node_names: "p n",
        params: R_PARAMS,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "C",
        what: "capacitor",
        nmin: 2,
        nmax: 2,
        node_names: "p n",
        params: C_PARAMS,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "L",
        what: "inductor",
        nmin: 2,
        nmax: 2,
        node_names: "p n",
        params: L_PARAMS,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "D",
        what: "diode",
        nmin: 2,
        nmax: 2,
        node_names: "a k",
        params: D_PARAMS,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "Q",
        what: "bipolar transistor",
        nmin: 3,
        nmax: 3,
        node_names: "c b e",
        params: Q_PARAMS,
        polarities: &["npn", "pnp"],
    },
    PrimSpec {
        element: "M",
        what: "MOSFET",
        nmin: 3,
        nmax: 4,
        node_names: "d g s [b]",
        params: M_PARAMS,
        polarities: &["nmos", "pmos"],
    },
    PrimSpec {
        element: "SW",
        what: "switch",
        nmin: 4,
        nmax: 4,
        node_names: "p n cp cn",
        params: SW_PARAMS,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "V",
        what: "voltage source",
        nmin: 2,
        nmax: 2,
        node_names: "p n",
        params: V_PARAMS,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "I",
        what: "current source",
        nmin: 2,
        nmax: 2,
        node_names: "p n",
        params: I_PARAMS,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "E",
        what: "voltage-controlled voltage source",
        nmin: 4,
        nmax: 4,
        node_names: "p n cp cn",
        params: E_PARAMS,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "G",
        what: "voltage-controlled current source",
        nmin: 4,
        nmax: 4,
        node_names: "p n cp cn",
        params: G_PARAMS,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "B",
        what: "behavioral source",
        nmin: 2,
        nmax: 2,
        node_names: "p n",
        params: NONE,
        polarities: NO_POL,
    },
    PrimSpec {
        element: "charge",
        what: "charge element",
        nmin: 2,
        nmax: 2,
        node_names: "p n",
        params: NONE,
        polarities: NO_POL,
    },
];

/// The primitive with this element name, if any.
pub fn find_prim(element: &str) -> Option<&'static PrimSpec> {
    PRIM_SPECS.iter().find(|s| s.element == element)
}

/// Element names of the primitives; without `with_b` also without `B` and `charge`, which
/// only exist in `elements`.
pub fn prim_types(with_b: bool) -> Vec<&'static str> {
    PRIM_SPECS
        .iter()
        .filter(|s| with_b || !matches!(s.element, "B" | "charge"))
        .map(|s| s.element)
        .collect()
}
