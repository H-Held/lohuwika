// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
use super::*;

const PATH: &str = "c.toml";

fn read(text: &str) -> Result<Config, LayoutError> {
    parse(PathBuf::from(PATH), text.as_bytes())
}

/// The whole E0705 text for `what` in line `line`.
fn assert_invalid(text: &str, line: usize, what: &str) {
    let e = read(text).expect_err(text);
    let want = format!("invalid config {PATH}:{line}: {what}");
    assert_eq!((e.code, e.message), ("E0705", want), "{text}");
}

#[test]
fn a_dc_setting_at_or_below_its_limit_is_refused() {
    let cases = [
        (
            "max_iterations = 0",
            "max_iterations must be an integer >= 1",
        ),
        (
            "max_iterations = 1.5",
            "max_iterations must be an integer >= 1",
        ),
        ("plating_um = 0", "plating_um must be a number > 0"),
        (
            "temperature_c = -234",
            "temperature_c must be a number > -234",
        ),
    ];
    for (line, what) in cases {
        assert_invalid(&format!("[dc]\n{line}\n"), 2, what);
    }
}

#[test]
fn a_dc_setting_just_above_its_limit_is_taken() {
    // Copper has resistance down to about -234.5 °C, so -233.9 °C is inside.
    let c = read("[dc]\nmax_iterations = 1\ntemperature_c = -233.9\n").expect("valid");
    assert_eq!((c.dc.max_iterations, c.dc.temperature_c), (1, -233.9));
}

#[test]
fn zero_is_allowed_for_same_percent_but_nothing_below() {
    assert_eq!(
        read("[compare]\nsame_percent = 0\n")
            .expect("valid")
            .same_percent,
        0.0
    );
    let text = "[compare]\nsame_percent = -0.001\n";
    assert_invalid(text, 2, "same_percent must be a number >= 0");
}

#[test]
fn only_the_clearance_of_the_crossings_may_be_zero() {
    let c = read("[crossings]\nclearance_mm = 0\n").expect("valid");
    assert_eq!(c.crossings.clearance_mm, 0.0);
    let text = "[crossings]\ncopper_um = 0\n";
    assert_invalid(text, 2, "copper_um must be a number > 0");
}

#[test]
fn a_group_name_that_cannot_be_a_file_name_is_refused() {
    for name in ["a..b", "a/b", "a:b", "a*b", "a?b", "a<b", "a|b", "a\\tb"] {
        let text = format!("[[group]]\nname = \"{name}\"\nmembers = []\n");
        let e = read(&text).expect_err(name);
        let start = format!("invalid config {PATH}:2: group name ");
        assert!(e.message.starts_with(&start), "{name}: {}", e.message);
        let end = "cannot be part of a file name (not allowed: .. / \\ : * ? \" < > | and control \
                   characters)";
        assert!(e.message.ends_with(end), "{name}: {}", e.message);
    }
}

#[test]
fn a_group_name_with_one_dot_and_a_space_is_taken() {
    let c = read("[[group]]\nname = \"rev 1.2\"\nmembers = [\"a\"]\n").expect("valid");
    assert_eq!(c.groups[0].name, "rev 1.2");
    assert_eq!(c.groups[0].members, ["a"]);
}

#[test]
fn a_dc_port_takes_only_the_values_of_its_kind() {
    let cases = [
        ("dc_sink", "current = 1", "dc_sink 'p' has no 'current'"),
        (
            "dc_source",
            "current = 1\nresistance = 1",
            "dc_source 'p' has no 'resistance'",
        ),
        ("dc_sink", "resistance = 0", "resistance must be > 0"),
        (
            "dc_sink",
            "layer = \"F.Cu\"",
            "dc_sink 'p' needs 'pad' or 'layer' with 'from' and 'to'",
        ),
    ];
    for (kind, extra, what) in cases {
        let text = format!("[[{kind}]]\nname = \"p\"\npad = \"J1.1\"\n{extra}\n");
        assert_invalid(&text, 1, what);
    }
}

#[test]
fn a_sink_without_voltage_is_held_at_zero_and_a_source_gets_none() {
    let text = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 2\n\
                [[dc_sink]]\nname = \"out\"\npad = \"J1.2\"\n";
    let c = read(text).expect("valid");
    assert_eq!(c.dc.sources[0].voltage, None);
    assert_eq!(c.dc.sinks[0].voltage, Some(0.0));
}

#[test]
fn a_dc_element_needs_two_pads_and_a_resistance_above_zero() {
    let pads = "dc_element 'r' needs 'pads' with two pads";
    let ohm = "dc_element 'r' needs 'resistance' > 0";
    let cases = [
        ("pads = [\"A.1\"]\nresistance = 1", pads),
        ("pads = [\"A.1\", \"A.2\", \"A.3\"]\nresistance = 1", pads),
        ("pads = [\"A.1\", \"A.2\"]", ohm),
        ("pads = [\"A.1\", \"A.2\"]\nresistance = 0", ohm),
    ];
    for (body, what) in cases {
        assert_invalid(&format!("[[dc_element]]\nname = \"r\"\n{body}\n"), 1, what);
    }
}

#[test]
fn a_value_that_is_no_finite_number_is_refused_at_its_line() {
    let text = "[[sense]]\nname = \"s\"\nmax_error_mv = \"5\"\n";
    assert_invalid(text, 3, "'max_error_mv' must be a number");
    let text = "[[coil]]\nname = \"c\"\nfrom = { layer = \"F.Cu\", from = [0, inf], \
                to = [1, 1] }\nto = \"A.1\"\n";
    assert_invalid(text, 3, "'from' must be [x, y] in mm");
}

/// A coil between two boxes on the layers `a` and `b`; the first is (0, 0) to (1, 1).
fn coil_between(a: &str, b: &str, from: &str, to: &str) -> Result<Config, LayoutError> {
    read(&format!(
        "[[coil]]\nname = \"c\"\nfrom = {{ layer = \"{a}\", from = [0, 0], to = [1, 1] }}\n\
         to = {{ layer = \"{b}\", from = {from}, to = {to} }}\n"
    ))
}

#[test]
fn coil_ends_whose_boxes_touch_are_the_same_copper() {
    // Corners given in either order; each box shares an edge with the one from (0, 0) to (1, 1).
    let want = format!("invalid config {PATH}:1: coil 'c': 'from' and 'to' are the same copper");
    for (from, to) in [
        ("[2, 1]", "[1, 0]"),
        ("[-1, 0]", "[0, 1]"),
        ("[0, -1]", "[1, 0]"),
    ] {
        let e = coil_between("F.Cu", "F.Cu", from, to).expect_err("refused");
        assert_eq!((e.code, e.message), ("E0705", want.clone()), "{from} {to}");
    }
}

#[test]
fn coil_ends_apart_in_one_direction_or_on_two_layers_are_taken() {
    assert!(coil_between("F.Cu", "F.Cu", "[1.001, 0]", "[2, 1]").is_ok());
    assert!(coil_between("F.Cu", "F.Cu", "[0, 1.001]", "[1, 2]").is_ok());
    assert!(coil_between("F.Cu", "B.Cu", "[0, 0]", "[1, 1]").is_ok());
}

#[test]
fn a_coil_without_an_end_or_with_a_leading_underscore_is_refused() {
    let want = "coil 'c' needs 'from': a pad \"REF.PAD\", or an area \
                { layer = \"F.Cu\", from = [x, y], to = [x, y] }";
    assert_invalid("[[coil]]\nname = \"c\"\nto = \"A.1\"\n", 1, want);
    let want = "coil name \"_c\" cannot be a name in a netlist (allowed: letters, digits, _ and \
                -, first a letter or a digit)";
    assert_invalid(
        "[[coil]]\nname = \"_c\"\nfrom = \"A.1\"\nto = \"A.2\"\n",
        1,
        want,
    );
}

fn live(source: &str) -> Result<Config, LayoutError> {
    read(&format!(
        "[[live.param]]\nelement = \"R1\"\nsource = \"{source}\"\n"
    ))
}

#[test]
fn a_live_trace_source_names_its_two_pads_in_order() {
    let c = live("dc:J1.1:U1.a.2").expect("valid");
    let pads = ["J1.1".to_owned(), "U1.a.2".to_owned()];
    assert_eq!(c.live[0].source, LiveSource::Trace(pads));
    assert_eq!(c.live[0].source.to_string(), "dc:J1.1:U1.a.2");
}

#[test]
fn a_live_source_with_a_missing_or_double_pad_is_refused() {
    for source in [
        "dc:A.1:A.1",
        "dc::A.2",
        "dc:A.1:",
        "dc:A.1",
        "loop:",
        "ac:x",
    ] {
        let what = format!(
            "'source' must be \"dc:<REF.PAD>:<REF.PAD>\" or \"loop:<name>\", got '{source}'"
        );
        let e = live(source).expect_err(source);
        let want = format!("invalid config {PATH}:1: {what}");
        assert_eq!((e.code, e.message), ("E0705", want));
    }
}

#[test]
fn a_quoted_string_is_read_back_unchanged() {
    // TOML basic string: a backslash and a quote need a backslash before them.
    assert_eq!(quoted("a\\b\"c"), "\"a\\\\b\\\"c\"");
    let text = format!("[[sensitive]]\nnet = {}\n", quoted("a\\b\"c"));
    assert_eq!(read(&text).expect("valid").sensitive, ["a\\b\"c"]);
}

#[test]
fn a_new_config_gets_the_entries_with_one_blank_line_between() {
    // Nothing is written: without a config path no file is read either.
    let new = [Decoupling::new("C1", "U1"), Decoupling::new("C2", "U1")];
    let added = add_decoupling(&Config::none(), &new, Path::new("b.kicad_pcb")).expect("valid");
    let want = "[[decoupling]]\ncap = \"C1\"\nic = \"U1\"\n\n\
                [[decoupling]]\ncap = \"C2\"\nic = \"U1\"\n";
    assert_eq!(added.text, want);
    assert_eq!(added.config.path, Path::new(DEFAULT_NAME));
    assert_eq!(added.before, None);
    assert_eq!(added.config.decoupling.len(), 2);
}

#[test]
fn a_new_entry_that_makes_the_config_invalid_gives_no_text() {
    let new = [Decoupling::new("C1", "U1"), Decoupling::new("C1", "U1")];
    let board = Path::new("b.kicad_pcb");
    let e = add_decoupling(&Config::none(), &new, board)
        .err()
        .expect("refused");
    // The second entry starts in line 5: three lines, one blank.
    let want = format!("invalid config {DEFAULT_NAME}:5: name 'C1:U1' used twice");
    assert_eq!((e.code, e.message), ("E0705", want));
}
