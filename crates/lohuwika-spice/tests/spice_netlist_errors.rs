// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Positive and negative tests of the netlist reader and flattener, one test per kind of
//! report entry (kind, element, feature and reason are compared exactly).
//!
//! The expected texts are those of the C++ reference (`engine/src/io/spice_netlist.cpp`,
//! `spice_lexer.cpp`); each was produced by the C++ `load_spice_file()`/`flatten()` on the
//! same input (the C++ test driver was built against `engine/include`). Locations use the
//! name `t.cir` for inline text and the fixtures under `tests/fixtures/` for includes.

use std::path::{Path, PathBuf};

use lohuwika_spice::expr::to_string;
use lohuwika_spice::netlist::{
    collect_definitions, flatten, load_spice_file, read_spice_file, read_spice_text, FlatNetlist,
    FlattenOptions, ReadOptions, ReportKind,
};

/// Directory of the fixture files.
fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

/// Path of a fixture file as the reader reports it (components joined, as the reader does).
fn fixture(rel: &str) -> String {
    rel.split('/')
        .fold(fixtures_dir(), |p, c| p.join(c))
        .to_string_lossy()
        .into_owned()
}

/// Flatten inline text (the first line is the title).
fn flat(body: &str) -> FlatNetlist {
    flat_with(body, &FlattenOptions::default())
}

fn flat_with(body: &str, fopt: &FlattenOptions) -> FlatNetlist {
    let deck = read_spice_text(
        &format!("* test\n{body}"),
        ".",
        "t.cir",
        &ReadOptions::default(),
    );
    flatten(&deck, fopt)
}

/// Assert that the report has exactly one entry with these fields.
fn assert_report(n: &FlatNetlist, kind: ReportKind, element: &str, feature: &str, reason: &str) {
    let hits = n
        .report
        .iter()
        .filter(|r| {
            r.kind == kind && r.element == element && r.feature == feature && r.reason == reason
        })
        .count();
    assert_eq!(
        hits, 1,
        "report [{kind}] [{element}] [{feature}] [{reason}] missing or repeated in {:#?}",
        n.report
    );
}

/// Assert that the report has an entry at `line` of `t.cir` with these fields.
fn assert_report_at(n: &FlatNetlist, line: usize, kind: ReportKind, feature: &str, reason: &str) {
    let hit = n
        .report
        .iter()
        .any(|r| r.line == line && r.kind == kind && r.feature == feature && r.reason == reason);
    assert!(
        hit,
        "report at line {line}: [{kind}] [{feature}] [{reason}] missing in {:#?}",
        n.report
    );
}

fn element_nodes(n: &FlatNetlist, name: &str) -> Vec<String> {
    n.find(name)
        .unwrap_or_else(|| panic!("element {name} missing"))
        .nodes
        .clone()
}

// ---- include files ---------------------------------------------------------------------

#[test]
fn missing_include_is_a_report() {
    let n = load_spice_file(
        &fixture("missing_include.cir"),
        &ReadOptions::default(),
        &FlattenOptions::default(),
    );
    let want = format!("file not found: {}", fixture("nothere.cir"));
    assert_report_at(
        &n,
        2,
        ReportKind::Unsupported,
        ".include nothere.cir",
        &want,
    );
    // The rest of the deck is still read.
    assert!(n.find("r1").is_some());
}

#[test]
fn unreadable_top_file_is_a_report() {
    let path = fixture("no_such_file.cir");
    let n = load_spice_file(&path, &ReadOptions::default(), &FlattenOptions::default());
    assert!(n.elements.is_empty());
    assert_eq!(n.report.len(), 1);
    assert_eq!(n.report[0].kind, ReportKind::Unsupported);
    assert_eq!(n.report[0].feature, "file");
    assert_eq!(n.report[0].reason, format!("file not readable: {path}"));
}

#[test]
fn include_chain_is_followed() {
    // Positive: nested includes are read in place, relative to the including file.
    let n = load_spice_file(
        &fixture("include_chain_top.cir"),
        &ReadOptions::default(),
        &FlattenOptions::default(),
    );
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert_eq!(element_nodes(&n, "r3"), ["c", "0"]);
    assert_eq!(element_nodes(&n, "r2"), ["b", "0"]);
    assert_eq!(element_nodes(&n, "r1"), ["top", "0"]);
    assert_eq!(n.files.len(), 3);
    // `.end` in an included file ends that file only; the top file goes on.
    assert!(n.find("r4").is_none());
    assert!(n.find("r1").is_some());
}

#[test]
fn include_depth_limit_stops_recursion() {
    // Negative: a file that includes itself stops at the depth limit with a report.
    let n = load_spice_file(
        &fixture("recursive/top.cir"),
        &ReadOptions::default(),
        &FlattenOptions::default(),
    );
    let want = format!("include depth exceeded: {}", fixture("recursive/self.cir"));
    assert_report(&n, ReportKind::Unsupported, "", ".include", &want);
    assert!(n.elements.is_empty());
}

#[test]
fn include_depth_limit_is_configurable() {
    // Positive: a chain of two includes is fine with depth 2 ...
    let mut ro = ReadOptions {
        max_include_depth: 2,
        ..ReadOptions::default()
    };
    let ok = load_spice_file(
        &fixture("include_chain_top.cir"),
        &ro,
        &FlattenOptions::default(),
    );
    assert!(ok.report.is_empty(), "{:#?}", ok.report);
    // ... and reported with depth 1 (the first include is already too deep).
    ro.max_include_depth = 1;
    let n = load_spice_file(
        &fixture("include_chain_top.cir"),
        &ro,
        &FlattenOptions::default(),
    );
    let want = format!("include depth exceeded: {}", fixture("include_chain/c.cir"));
    assert_report(&n, ReportKind::Unsupported, "", ".include", &want);
    assert!(n.find("r3").is_none());
    assert!(n.find("r2").is_some());
}

#[test]
fn lib_section_selection_and_missing_section() {
    // Positive: the requested section of a library file is read.
    let mut ro = ReadOptions::default();
    ro.path_vars.insert(
        "lib".to_owned(),
        fixtures_dir().to_string_lossy().into_owned(),
    );
    let deck = read_spice_text(
        "* top\n.lib @LIB@/models.lib typ\nR9 q 0 1\n",
        ".",
        "t.cir",
        &ro,
    );
    let n = flatten(&deck, &FlattenOptions::default());
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert_eq!(element_nodes(&n, "r1"), ["x", "0"]);
    assert_eq!(
        n.find("r1").map(|e| e.args.clone()),
        Some(vec!["1k".to_owned()])
    );
    assert!(n.find("r1").is_some_and(|e| e.args == ["1k"]));
    // Negative: a section that the file does not contain is reported at the file's start.
    let deck = read_spice_text(
        "* top\n.lib models.lib nope\nR9 q 0 1\n",
        &fixtures_dir().to_string_lossy(),
        "t.cir",
        &ReadOptions::default(),
    );
    let n = flatten(&deck, &FlattenOptions::default());
    let want = format!("section not found in {}", fixture("models.lib"));
    assert_report_at(&n, 2, ReportKind::Unsupported, ".lib nope", &want);
    assert!(n.find("r9").is_some());
}

#[test]
fn lib_file_missing_is_a_report() {
    let n = flat(".lib nofile.lib tt\nR1 a 0 1\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".include nofile.lib",
        "file not found: nofile.lib",
    );
}

#[test]
fn placeholder_without_value_is_a_report() {
    // Negative: an unknown @NAME@ placeholder in an include path.
    let n = flat(".include @NOPE@/x.cir\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        "placeholder @nope@",
        "placeholder without a value (ReadOptions::path_vars)",
    );
}

#[test]
fn placeholder_with_value_is_replaced() {
    // Positive: a placeholder is replaced case-insensitively by the value.
    let mut ro = ReadOptions::default();
    ro.path_vars.insert(
        "INC".to_owned(),
        fixtures_dir().to_string_lossy().into_owned(),
    );
    let deck = read_spice_text(
        "* top\n.include @inc@/include_chain/c.cir\n",
        ".",
        "t.cir",
        &ro,
    );
    let n = flatten(&deck, &FlattenOptions::default());
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert_eq!(element_nodes(&n, "r3"), ["c", "0"]);
}

// ---- reader: title, lines, comments, control, end --------------------------------------

#[test]
fn empty_file_has_no_lines_and_no_report() {
    // Positive (boundary): an empty text has an empty title and nothing else.
    let deck = read_spice_text("", ".", "t.cir", &ReadOptions::default());
    assert_eq!(deck.title, "");
    assert!(deck.lines.is_empty());
    assert!(deck.report.is_empty());
    // A title alone is a deck without elements.
    let n = flat("");
    assert!(n.elements.is_empty());
    assert!(n.report.is_empty());
}

#[test]
fn comments_and_continuations_are_read() {
    // Positive: `$` and `;` comments, comment lines, and `+` continuation lines.
    let n = load_spice_file(
        &fixture("comments.cir"),
        &ReadOptions::default(),
        &FlattenOptions::default(),
    );
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert_eq!(
        n.find("r1").map(|e| e.args.clone()),
        Some(vec!["1k".to_owned()])
    );
    assert_eq!(element_nodes(&n, "c1"), ["a", "0"]);
    assert_eq!(element_nodes(&n, "r2"), ["b", "0"]);
    assert_eq!(n.elements.len(), 3);
}

#[test]
fn continuation_without_a_first_line_is_kept_as_a_line() {
    // Positive boundary: a `+` line with no line before it becomes a line of its own.
    let n = flat("+ R1 a 0\n+ 1k\nR2 b 0 2\n");
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert_eq!(
        n.find("r1").map(|e| e.args.clone()),
        Some(vec!["1k".to_owned()])
    );
    assert!(n.find("r2").is_some());
}

#[test]
fn control_block_without_endc_is_a_note() {
    let deck = read_spice_text(
        "* t\n.control\nrun\n",
        ".",
        "t.cir",
        &ReadOptions::default(),
    );
    assert_eq!(deck.control.len(), 1);
    assert_eq!(deck.control[0].text, "run");
    assert!(deck.report.iter().any(|r| r.kind == ReportKind::Note
        && r.element.is_empty()
        && r.feature == ".control"
        && r.reason == ".endc missing"
        && r.line == 0));
}

#[test]
fn control_block_positive() {
    // Positive: lines between .control and .endc are kept apart and not elements.
    let n = flat(".control\nrun\n.endc\nR1 a 0 1\n");
    assert_eq!(n.control.len(), 1);
    assert_eq!(n.control[0].text, "run");
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert!(n.find("r1").is_some());
}

#[test]
fn end_as_first_line_reads_nothing() {
    // Negative boundary: `.end` stops reading; lines after it are not elements.
    let n = flat(".end\nR1 a 0 1\n");
    assert!(n.elements.is_empty());
    assert!(n.report.is_empty());
}

#[test]
fn unknown_directive_is_reported() {
    let n = flat(".tran 1n 1m\n.foo 1\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        ".foo",
        "directive .foo",
        "directive not supported",
    );
    // The known directive is kept.
    assert!(n.directives.iter().any(|d| d.name == ".tran"));
    assert!(n.directives.iter().any(|d| d.name == ".foo"));
}

#[test]
fn unsupported_directives_are_reported() {
    let n = flat(".func f(x)={x*2}\n.global vdd\n.csparam c=1\n");
    for feature in [".func", ".global", ".csparam"] {
        assert_report(
            &n,
            ReportKind::Unsupported,
            "",
            feature,
            "directive not supported",
        );
    }
}

#[test]
fn directive_inside_subckt_is_not_evaluated() {
    let n = flat(".subckt S a\n.tran 1n 1m\nR1 a 0 1\n.ends\nX1 n S\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "x1",
        "directive .tran in .subckt",
        "directives inside subcircuits are not evaluated",
    );
    assert!(n.find("r.x1.r1").is_some());
}

#[test]
fn ic_directive_is_known() {
    // Positive: `.ic` is a known directive (no report).
    let n = flat(".ic v(a)=1\nR1 a 0 1\n");
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert!(n.directives.iter().any(|d| d.name == ".ic"));
}

// ---- subcircuits -----------------------------------------------------------------------

#[test]
fn undefined_subcircuit_is_reported() {
    let n = flat("X1 a b NIX\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "x1",
        "subcircuit nix",
        "subcircuit not defined",
    );
}

#[test]
fn instance_without_subcircuit_name_is_reported() {
    let n = flat("X1\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "x1",
        "X",
        "subcircuit name missing",
    );
}

#[test]
fn subcircuit_without_name_is_reported() {
    let n = flat(".subckt\nR1 a 0 1\n.ends\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".subckt",
        "subcircuit name missing",
    );
    // The `.ends` then has no open subcircuit.
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".ends",
        ".ends without .subckt",
    );
}

#[test]
fn subcircuit_without_ends_is_reported() {
    let n = flat(".subckt s a\nR1 a 0 1\n.end\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "s",
        ".subckt s",
        ".ends missing",
    );
}

#[test]
fn ends_with_other_name_is_a_note() {
    let n = flat(".subckt S a b\nR1 a b 1\n.ends T\nX1 n1 n2 S\n");
    assert_report(
        &n,
        ReportKind::Note,
        "s",
        ".ends t",
        "name does not match .subckt s",
    );
    // Positive counterpart: the matching name gives no note.
    let ok = flat(".subckt S a b\nR1 a b 1\n.ends s\nX1 n1 n2 S\n");
    assert!(ok.report.is_empty(), "{:#?}", ok.report);
}

#[test]
fn subcircuit_defined_twice_is_a_note() {
    let n = flat(".subckt S a\nR1 a 0 1\n.ends\n.subckt S a\nR2 a 0 2\n.ends\nX1 n S\n");
    assert_report(
        &n,
        ReportKind::Note,
        "s",
        ".subckt s",
        "subcircuit defined twice, the last definition applies",
    );
    // The last definition applies.
    assert!(n.find("r.x1.r2").is_some());
    assert!(n.find("r.x1.r1").is_none());
}

#[test]
fn connection_count_mismatch_is_reported() {
    let n = flat(".subckt S a b\nR1 a b 1\n.ends\nX1 n1 S\nX2 n2 n3 S\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "x1",
        "subcircuit s",
        "connection count 1 instead of 2",
    );
    // Positive counterpart: the right count is expanded.
    assert!(n.find("r.x2.r1").is_some());
}

#[test]
fn instance_parameter_not_declared_is_reported() {
    let n = flat(".subckt S a params: p=1\nR1 a 0 {p}\n.ends\nX1 n S z=3\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "x1",
        "parameter z",
        "not declared in .subckt s",
    );
}

#[test]
fn instance_multiplier_is_reported() {
    let n = flat(".subckt S a\nR1 a 0 1\n.ends\nX1 n S m=2\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "x1",
        "instance multiplier m",
        "m is not declared as a parameter of s",
    );
}

#[test]
fn unreadable_value_in_instance_parameters_is_an_expression_error() {
    // "p=1 q": the trailing word is part of the value, which then fails to parse.
    let n = flat(".subckt S a params: p=1\nR1 a 0 {p}\n.ends\nX1 n S p=1 q\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "x1",
        "parameter p",
        "unexpected character 'q' at position 2 in '1 q'",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r.x1.r1",
        "parameter expression {p}",
        "unknown name 'p'",
    );
}

#[test]
fn subcircuit_default_parameter_error_is_reported() {
    let n = flat(".subckt S a params: p={nope}\nR1 a 0 1\n.ends\nX1 n S\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "x1",
        "parameter p",
        "unknown name 'nope'",
    );
}

#[test]
fn recursive_subcircuit_stops_at_depth_limit() {
    // Negative: a subcircuit that instantiates itself is cut at the nesting limit.
    let n = load_spice_file(
        &fixture("recursive/subckt.cir"),
        &ReadOptions::default(),
        &FlattenOptions::default(),
    );
    let reports: Vec<_> = n
        .report
        .iter()
        .filter(|r| r.feature == "subcircuit s" && r.reason == "nesting depth exceeded")
        .collect();
    assert_eq!(reports.len(), 1, "{:#?}", n.report);
    assert_eq!(reports[0].kind, ReportKind::Unsupported);
    assert_eq!(reports[0].line, 4);
    // Positive counterpart: 50 levels are expanded (one resistor per level).
    let rs = n.elements.iter().filter(|e| e.kind == 'r').count();
    assert_eq!(rs, 50);
}

#[test]
fn deep_subcircuit_chain_stops_at_default_depth() {
    let n = load_spice_file(
        &fixture("deep/chain.cir"),
        &ReadOptions::default(),
        &FlattenOptions::default(),
    );
    assert_report_at(
        &n,
        150,
        ReportKind::Unsupported,
        "subcircuit s51",
        "nesting depth exceeded",
    );
    assert!(n.find("r.x0.x1").is_none());
}

#[test]
fn nesting_depth_option_is_respected() {
    // Positive: depth 2 holds the two levels of the chain (top -> S1 -> S2).
    let text = ".subckt S1 a\nX1 a S2\n.ends\n.subckt S2 a\nR1 a 0 1\n.ends\nX0 q S1\n";
    let ok = flat_with(text, &FlattenOptions { max_depth: 2 });
    assert!(ok.report.is_empty(), "{:#?}", ok.report);
    assert!(ok.find("r.x0.x1.r1").is_some());
    // Negative: depth 1 stops the second level.
    let n = flat_with(text, &FlattenOptions { max_depth: 1 });
    assert_report(
        &n,
        ReportKind::Unsupported,
        "x0.x1",
        "subcircuit s2",
        "nesting depth exceeded",
    );
    assert!(n.find("r.x0.x1.r1").is_none());
}

// ---- elements --------------------------------------------------------------------------

#[test]
fn unknown_function_is_reported() {
    let n = flat("B1 a 0 V=foo(v(b))\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "b1",
        "function foo",
        "unknown function 'foo'",
    );
}

#[test]
fn expression_syntax_error_is_reported_and_kept() {
    let n = flat("B1 a 0 V=1+\nR1 a 0 {1 +}\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "b1",
        "expression",
        "operand expected, found '<end>' at position 2 in '1+'",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r1",
        "parameter expression {1 +}",
        "operand expected, found '}' at position 4 in '{1 +}'",
    );
    // The element is still there, with the text it had.
    assert_eq!(
        n.find("r1").map(|e| e.args.clone()),
        Some(vec!["{1 +}".to_owned()])
    );
}

#[test]
fn unbalanced_braces_are_expression_errors() {
    let n = flat("R1 a 0 {(1+2}\nR2 a 0 {1+2))}\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r1",
        "parameter expression {(1+2}",
        "expected ')', found '<end>' at position 6 in '{(1+2}'",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r2",
        "parameter expression {1+2))}",
        "unexpected character ')' at position 5 in '{1+2))}'",
    );
}

#[test]
fn time_is_only_allowed_in_sources() {
    // Positive: `time` is allowed in a B source (a time-dependent value).
    let n = flat("B1 a 0 V=time*2\n");
    assert!(n.report.is_empty(), "{:#?}", n.report);
    let expr = n.find("b1").and_then(|e| e.expr.as_ref()).map(to_string);
    assert_eq!(expr.as_deref(), Some("(time * 2)"));
    // Negative: in an element value, which is a parameter expression, it is an error.
    let n = flat("R1 a 0 {time}\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r1",
        "parameter expression {time}",
        "'time' in a parameter expression",
    );
    assert_eq!(
        n.find("r1").map(|e| e.args.clone()),
        Some(vec!["{time}".to_owned()])
    );
}

#[test]
fn b_source_without_key_is_reported() {
    let n = flat("B1 a 0 foo\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "b1",
        "value",
        "expression of the form key=... expected",
    );
}

#[test]
fn too_few_nodes_are_reported() {
    let n = flat("R1 a\nC1\nE1 a 0\nM1 a b\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r1",
        "nodes",
        "too few nodes (2 expected)",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "c1",
        "nodes",
        "too few nodes (2 expected)",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "e1",
        "nodes",
        "too few nodes (4 expected)",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "m1",
        "nodes",
        "too few nodes (4 expected)",
    );
    // Positive counterpart: the element with enough nodes is fine.
    let ok = flat("R1 a 0 1\n");
    assert!(ok.report.is_empty(), "{:#?}", ok.report);
}

#[test]
fn form_not_supported_is_reported() {
    let n = flat("E1 a 0 poly(1) b 0 0 1\nG1 a 0 table {v(b)} (0,0)\nF1 a 0 poly(1) V1 0 1\nH1 a 0 poly(1) V1 0 1\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "e1",
        "e poly",
        "form not supported",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "g1",
        "g table",
        "form not supported",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "f1",
        "f poly",
        "form not supported",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "h1",
        "h poly",
        "form not supported",
    );
}

#[test]
fn controlled_elements_not_supported_are_reported() {
    // Test-Change TC-331-1: K is supported since LoHuWiKa#331, so it is no longer reported;
    // its inductors and factor are stored instead. The W check is unchanged.
    let n = flat("K1 l1 l2 0.9\nL1 a 0 1\nL2 b 0 1\nW1 a 0 V1 1\nVx a 0 1\n");
    assert!(
        n.report.iter().all(|r| r.element != "k1"),
        "{:#?}",
        n.report
    );
    let k = n.find("k1").expect("k1");
    assert_eq!(k.refs, ["l1", "l2"]);
    assert_eq!(k.args, ["0.9"]);
    assert_report(
        &n,
        ReportKind::Unsupported,
        "w1",
        "W",
        "current-controlled switch is not supported",
    );
    // Positive counterpart: the inductors themselves are elements.
    assert!(n.find("l1").is_some() && n.find("l2").is_some());
}

#[test]
fn element_types_without_support_are_reported() {
    let n = flat("J1 d g s jm\nT1 a 0 b 0 Z0=50\nO1 a 0 b c mdl\nU1 a b c d e\nZ1 a 0 b 0 mdl\n");
    for (name, letter) in [
        ("j1", "J"),
        ("t1", "T"),
        ("o1", "O"),
        ("u1", "U"),
        ("z1", "Z"),
    ] {
        assert_report(
            &n,
            ReportKind::Unsupported,
            name,
            letter,
            "element type not supported",
        );
    }
}

#[test]
fn diode_and_mos_with_undefined_model() {
    // Negative: a model name that is not defined; the element keeps the name.
    let n = flat("D1 a b NOPE\nM1 d g s b NOPE3\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "d1",
        "model nope",
        "model not defined",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "m1",
        "model",
        "no defined model found at position 4 or 5",
    );
    // Positive counterpart: the defined model is used.
    let ok = flat(".model DM D(Is=1f)\nD1 a b DM\n");
    assert!(ok.report.is_empty(), "{:#?}", ok.report);
    assert_eq!(
        ok.find("d1").map(|e| e.model.clone()),
        Some("dm".to_owned())
    );
}

#[test]
fn mos_without_model_is_reported_at_position_four_or_five() {
    let n = flat("M1 d g s b 1 w=1u\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "m1",
        "model",
        "no defined model found at position 4 or 5",
    );
}

#[test]
fn zener_model_type_is_reported_when_used() {
    let n = flat(".model DZ ZENER(bv=5)\nD1 a b DZ\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "d1",
        "model type zener",
        "model type not supported (model dz)",
    );
    // Positive counterpart: a diode model of a supported type is not reported.
    let ok = flat(".model DM D(bv=5)\nD1 a b DM\n");
    assert!(ok.report.is_empty(), "{:#?}", ok.report);
}

// ---- models ----------------------------------------------------------------------------

#[test]
fn model_without_name_or_type_is_reported() {
    let n = flat(".model\nR1 a 0 1\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".model",
        "model name or type missing",
    );
}

#[test]
fn model_missing_closing_parenthesis_is_reported() {
    let n = flat(".model NM NMOS(level=1\nM1 d g s b NM\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".model",
        "missing ')' in .model",
    );
}

#[test]
fn duplicate_model_is_a_note() {
    let n = flat(".model DM D(is=1f)\n.model dm D(is=2f)\nD1 a 0 DM\n");
    assert_report(
        &n,
        ReportKind::Note,
        "dm",
        ".model dm",
        "duplicate model name (t.cir:2), the last definition applies",
    );
    // The last definition applies.
    let is = n
        .models
        .get("dm")
        .and_then(|m| m.params.first().map(|p| p.1));
    assert_eq!(is, Some(2e-15));
}

#[test]
fn model_parameter_expression_error_is_reported() {
    let n = flat(".model N1 NMOS(level={zz})\nM1 d g s b N1\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "n1",
        "model parameter level",
        "unknown name 'zz'",
    );
}

// ---- parameters ------------------------------------------------------------------------

#[test]
fn unreadable_param_lines_are_reported() {
    let n = flat(".param\nR1 a 0 1\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".param",
        "unreadable parameter line",
    );
    let n = flat(".param x 1 y 2\nR1 a 0 {x}\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".param",
        "unreadable parameter line",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r1",
        "parameter expression {x}",
        "unknown name 'x'",
    );
}

#[test]
fn bad_param_expression_is_reported() {
    let n = flat(".param x=1+\nR1 a 0 {x}\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".param x",
        "operand expected, found '<end>' at position 2 in '1+'",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r1",
        "parameter expression {x}",
        "unknown name 'x'",
    );
}

#[test]
fn circular_params_are_reported_both_ways() {
    let n = flat(".param x={y+1}\n.param y={x+1}\nR1 a 0 {x}\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".param x",
        "unknown name 'y'",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".param y",
        "unknown name 'x'",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r1",
        "parameter expression {x}",
        "unknown name 'x'",
    );
}

#[test]
fn forward_reference_is_resolved() {
    // Positive counterpart: a parameter may use one defined later.
    let n = flat(".param x={y+1}\n.param y=2\nR1 a 0 {x}\n");
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert_eq!(n.global_params.get("x"), Some(&3.0));
    assert_eq!(
        n.find("r1").map(|e| e.args.clone()),
        Some(vec!["3".to_owned()])
    );
}

#[test]
fn parameter_out_of_range_is_reported() {
    // Negative: "1e400" is out of the double range (C++ throws std::out_of_range here,
    // which is not a report at all; Rust reports it).
    let n = flat(".param x=1e400\nR1 a 0 {x}\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".param x",
        "number out of range '1e400' at position 0 in '1e400'",
    );
    assert_report(
        &n,
        ReportKind::Unsupported,
        "r1",
        "parameter expression {x}",
        "unknown name 'x'",
    );
}

#[test]
fn division_by_zero_in_parameter_is_not_a_report() {
    // Documented behaviour (same as the C++ reference): IEEE infinity, no report.
    let n = flat(".param x=1/0\nR1 a 0 {x}\n");
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert_eq!(
        n.find("r1").map(|e| e.args.clone()),
        Some(vec!["inf".to_owned()])
    );
}

#[test]
fn subcircuit_parameter_scope_is_dynamic() {
    // Positive: the .param inside a subcircuit sees the instance parameters.
    let n = flat(
        ".param k=3\n.subckt S a params: p=2\n.param q={p*k}\nR1 a 0 {q}\n.ends\nX1 n S p=5\n",
    );
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert_eq!(
        n.find("r.x1.r1").map(|e| e.args.clone()),
        Some(vec!["15".to_owned()])
    );
}

// ---- files and reading options -----------------------------------------------------------

#[test]
fn read_file_matches_read_text() {
    // Positive: reading a file and reading its text give the same deck.
    let path = fixture("comments.cir");
    let from_file = read_spice_file(&path, &ReadOptions::default());
    let text = std::fs::read_to_string(&path).expect("fixture");
    let from_text = read_spice_text(
        &text,
        &fixtures_dir().to_string_lossy(),
        &path,
        &ReadOptions::default(),
    );
    assert_eq!(from_file.title, from_text.title);
    assert_eq!(from_file.lines, from_text.lines);
    assert_eq!(from_file.files, vec![path]);
}

// ---- include paths, directives and the reader's helpers -------------------------------

#[test]
fn bom_and_quoted_includes_are_read() {
    // Positive: a UTF-8 byte order mark at the start of an included file is skipped, and
    // quoted include paths work (single and double quotes).
    let n = load_spice_file(
        &fixture("quoted.cir"),
        &ReadOptions::default(),
        &FlattenOptions::default(),
    );
    assert_eq!(
        n.find("r5").map(|e| e.args.clone()),
        Some(vec!["5".to_owned()])
    );
    assert_eq!(element_nodes(&n, "r3"), ["c", "0"]);
    assert_eq!(
        n.find("f1").map(|e| e.refs.clone()),
        Some(vec!["v1".to_owned()])
    );
    // Negative: the only problem in the file is the bad directive expression.
    assert_eq!(n.report.len(), 1, "{:#?}", n.report);
    assert_report(
        &n,
        ReportKind::Unsupported,
        ".tran",
        "parameter expression {bad+}",
        "operand expected, found '}' at position 5 in '{bad+}'",
    );
    // Positive: the valid directive has its braces evaluated in place.
    let tran = n
        .directives
        .iter()
        .find(|d| d.name == ".tran")
        .expect("tran kept");
    let value: f64 = tran.tokens[1].parse().expect("evaluated number");
    assert!((value - 4e-9).abs() < 1e-21, "{:?}", tran.tokens);
    assert_eq!(tran.tokens[2], "1m");
}

#[test]
fn unterminated_quote_takes_the_rest_of_the_line() {
    // Negative: without the closing quote the path is the rest of the line.
    let n = flat(".include \"nofile.cir\nR1 a 0 1\n");
    assert_report(
        &n,
        ReportKind::Unsupported,
        "",
        ".include nofile.cir",
        "file not found: nofile.cir",
    );
    assert!(n.find("r1").is_some());
}

#[test]
fn directive_with_bad_expression_keeps_the_token() {
    // Negative: a directive whose braces do not evaluate keeps the text as written.
    let n = flat(".tran {1 +} 1m\n");
    let tran = n
        .directives
        .iter()
        .find(|d| d.name == ".tran")
        .expect("tran kept");
    assert_eq!(tran.tokens, [".tran", "{1 +}", "1m"]);
    assert_report(
        &n,
        ReportKind::Unsupported,
        ".tran",
        "parameter expression {1 +}",
        "operand expected, found '}' at position 4 in '{1 +}'",
    );
}

#[test]
fn element_helpers_count_missing_and_find() {
    // Test-Change TC-331-5: K is supported since LoHuWiKa#331; the unsupported line is J1.
    let n = flat("R1 a 0 1\nR2 b 0 1\nC1 a 0 1p\nK1 l1 l2 1\nL1 a 0 1\nL2 b 0 1\nJ1 a b 0 jm\n");
    let counts = n.count_by_type();
    assert_eq!(counts.get(&'r'), Some(&2));
    assert_eq!(counts.get(&'c'), Some(&1));
    assert_eq!(counts.get(&'l'), Some(&2));
    assert_eq!(counts.get(&'k'), Some(&1));
    assert_eq!(counts.get(&'v'), None, "no voltage sources");
    // Positive: the element with the name is found; negative: an unknown name is not.
    assert!(n.find("r2").is_some());
    assert!(n.find("r3").is_none());
    // Only the J line is unsupported.
    let missing = n.missing();
    assert_eq!(missing.len(), 1);
    assert_eq!(
        (missing[0].element.as_str(), missing[0].feature.as_str()),
        ("j1", "J")
    );
    // A clean deck has nothing missing.
    assert!(flat("R1 a 0 1\n").missing().is_empty());
}

#[test]
fn collect_definitions_positive_and_negative() {
    let deck = read_spice_text(
        "* t\n.subckt S a params: p=1\nR1 a 0 {p}\n.ends\n.model DM D(is=1f)\n.param x=2\n",
        ".",
        "t.cir",
        &ReadOptions::default(),
    );
    let mut report = Vec::new();
    let defs = collect_definitions(&deck, &mut report);
    assert!(report.is_empty(), "{report:#?}");
    assert_eq!(defs.subckts.len(), 1);
    assert_eq!(defs.subckts[0].name, "s");
    assert_eq!(defs.subckts[0].defaults, [("p".to_owned(), "1".to_owned())]);
    assert!(defs.scopes[0].models.contains_key("dm"));
    assert_eq!(defs.scopes[0].params, [("x".to_owned(), "2".to_owned())]);
    // Negative: a subcircuit without a name is reported and defines nothing.
    let bad = read_spice_text(
        "* t\n.subckt\n.ends\n",
        ".",
        "t.cir",
        &ReadOptions::default(),
    );
    let mut report = Vec::new();
    let defs = collect_definitions(&bad, &mut report);
    assert!(defs.subckts.is_empty());
    assert_eq!(report.len(), 2);
    assert_eq!(report[0].feature, ".subckt");
    assert_eq!(report[0].reason, "subcircuit name missing");
    assert_eq!(report[1].reason, ".ends without .subckt");
}

#[test]
fn report_kinds_have_their_names() {
    // Positive: the names used in the reports.
    assert_eq!(ReportKind::Unsupported.as_str(), "unsupported");
    assert_eq!(ReportKind::Approximation.as_str(), "approximation");
    assert_eq!(ReportKind::Ignored.as_str(), "ignored");
    assert_eq!(ReportKind::Note.to_string(), "note");
}

#[test]
fn approximation_and_ignored_are_never_produced() {
    // Negative: the reader and the flattener only produce `unsupported` and `note`; a
    // deck that uses many features gives no `approximation` or `ignored` entry.
    let n = load_spice_file(
        &fixture("basic_all.cir"),
        &ReadOptions::default(),
        &FlattenOptions::default(),
    );
    assert!(!n.report.is_empty());
    assert!(n
        .report
        .iter()
        .all(|r| matches!(r.kind, ReportKind::Unsupported | ReportKind::Note)));
}

#[test]
fn empty_continuations_and_comment_only_lines_are_dropped() {
    // Negative: a `+` with nothing after it and comment-only lines produce no line, no
    // element and no report.
    let n = flat("+\n$ only comment\n+ ; nothing\nR1 a 0 1\n");
    assert!(n.report.is_empty(), "{:#?}", n.report);
    assert_eq!(n.elements.len(), 1);
    assert_eq!(n.elements[0].name, "r1");
}
