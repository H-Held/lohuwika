// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Port of engine/tests/spice_netlist_test.cpp: reading, parameter scopes, subcircuit
//! flattening with ngspice names, and the report (the C++ modes `basic` and `errors`).

use lohuwika_spice::expr::to_string;
use lohuwika_spice::netlist::{
    flatten, load_spice_file, read_spice_text, FlatNetlist, FlattenOptions, ReadOptions, ReportKind,
};

const SPICE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/spice");

/// Collects failed checks; the test asserts that none failed.
struct Checks(Vec<String>);

impl Checks {
    fn expect(&mut self, ok: bool, msg: impl Into<String>) {
        if !ok {
            self.0.push(msg.into());
        }
    }
    fn finish(self, mode: &str) {
        for m in &self.0 {
            println!("FAIL {m}");
        }
        assert!(self.0.is_empty(), "{mode}: {} failures", self.0.len());
    }
}

/// True when the report has an entry of `kind` whose feature contains `feature` and whose
/// element equals `element` (empty = any).
fn has_report(n: &FlatNetlist, kind: ReportKind, feature: &str, element: &str) -> bool {
    n.report.iter().any(|r| {
        r.kind == kind
            && r.feature.contains(feature)
            && (element.is_empty() || r.element == element)
    })
}

/// Check element `name`: nodes and, when given, the first argument and the model key.
fn check_element(
    c: &mut Checks,
    n: &FlatNetlist,
    name: &str,
    nodes: &[&str],
    arg0: &str,
    model: &str,
) {
    let Some(e) = n.find(name) else {
        c.expect(false, format!("element {name} missing"));
        return;
    };
    let want: Vec<String> = nodes.iter().map(|s| (*s).to_owned()).collect();
    c.expect(
        e.nodes == want,
        format!(
            "{name} nodes [{}] != [{}]",
            e.nodes.join(" "),
            nodes.join(" ")
        ),
    );
    if !arg0.is_empty() {
        let got = e.args.first().map_or("<none>", String::as_str);
        c.expect(got == arg0, format!("{name} arg0 {got} != {arg0}"));
    }
    if !model.is_empty() {
        c.expect(
            e.model == model,
            format!("{name} model {} != {model}", e.model),
        );
    }
}

/// Expression of element `name` as text (`None` when absent or not parsed).
fn find_expr(n: &FlatNetlist, name: &str) -> Option<String> {
    n.find(name).and_then(|e| e.expr.as_ref()).map(to_string)
}

#[test]
fn basic() {
    let mut ro = ReadOptions::default();
    ro.path_vars
        .insert("inc".to_owned(), format!("{SPICE_DIR}/inc"));
    let n = load_spice_file(
        &format!("{SPICE_DIR}/basic.cir"),
        &ro,
        &FlattenOptions::default(),
    );
    let mut c = Checks(Vec::new());
    c.expect(
        n.title.contains("Basic test"),
        format!("title: {}", n.title),
    );
    check_element(&mut c, &n, "v1", &["in", "0"], "dc", "");
    check_element(&mut c, &n, "r1", &["in", "mid"], "2000", "");
    // XA: gain=3 -> g2 = 6; ports in->mid, gnd->0, y->out.
    check_element(&mut c, &n, "e.xa.e1", &["out", "0", "mid", "0"], "6", "");
    check_element(&mut c, &n, "e.xb.e1", &["o2", "0", "out", "0"], "4", "");
    check_element(&mut c, &n, "r.xa.rin", &["mid", "0"], "10k", "");
    check_element(&mut c, &n, "v.xa.vm", &["out", "xa.ym"], "0", "");
    check_element(&mut c, &n, "r.xa.rloc", &["xa.loc", "0"], "1", "");
    check_element(&mut c, &n, "r.xa.rg", &["0", "0"], "1", "");
    check_element(&mut c, &n, "d.xa.xinner.dd", &["mid", "xa.loc"], "", "dx");
    check_element(&mut c, &n, "r.xd.rp", &["mid", "0"], "1", "");
    {
        let b = n.find("b.xa.bi");
        c.expect(
            b.is_some_and(|e| e.expr.is_some() && e.expr_key == "i"),
            "b.xa.bi expression",
        );
        let got = find_expr(&n, "b.xa.bi").unwrap_or_default();
        c.expect(
            got == "(((1 * v(mid,0)) / 1000) + (i(v.xa.vm) * 0))",
            format!("b.xa.bi: {got}"),
        );
        let got = find_expr(&n, "b.xc.bi").unwrap_or_default();
        c.expect(got.contains("(2 * v(mid,0))"), "b.xc.bi uses m=2");
        let got = find_expr(&n, "bout").unwrap_or_else(|| "<none>".to_owned());
        c.expect(
            got == "(((v(out) * 1000) / 1000) + time)",
            format!("bout: {got}"),
        );
    }
    c.expect(
        n.find("k1")
            .is_some_and(|e| e.refs == ["l1", "l2"] && e.args.len() == 1),
        "k1 refs",
    );
    c.expect(n.find("rinc").is_some(), "include with @INC@ placeholder");
    c.expect(n.find("rlib").is_some(), ".lib section typ included");
    c.expect(n.find("rworst").is_none(), ".lib section worst excluded");
    c.expect(n.find("r_after_end").is_none(), "line after .end ignored");
    // Test-Change TC-331-4: K is supported since LoHuWiKa#331, so it is no longer reported.
    c.expect(
        !n.report.iter().any(|r| r.element == "k1"),
        "K not reported",
    );
    c.expect(
        has_report(&n, ReportKind::Unsupported, "J", "j1"),
        "J reported",
    );
    c.expect(
        has_report(&n, ReportKind::Unsupported, "parameter unknown", "xc"),
        "undeclared instance parameter",
    );
    c.expect(
        has_report(&n, ReportKind::Unsupported, "instance multiplier m", "xd"),
        "instance multiplier m",
    );
    // TC-331-4: 3 instead of 4, the K entry is gone; J, xc and xd stay.
    c.expect(
        n.missing().len() == 3,
        format!("exactly 3 unsupported entries, got {}", n.missing().len()),
    );
    c.expect(
        n.directives.len() == 2
            && n.directives[0].name == ".tran"
            && n.directives[1].name == ".options",
        "directives",
    );
    c.expect(
        n.control.len() == 2 && n.control[1].text == "meas tran x avg v(out)",
        "control block",
    );
    c.expect(
        n.global_params.get("rload") == Some(&2000.0),
        "forward reference in global .param",
    );
    c.expect(
        n.models.get("dx").is_some_and(|m| m.params.len() == 2),
        "model dx",
    );
    c.finish("basic");
}

/// Flatten inline text (a title line is added).
fn flat(body: &str) -> FlatNetlist {
    flatten(
        &read_spice_text(
            &format!("* test\n{body}"),
            ".",
            "<text>",
            &ReadOptions::default(),
        ),
        &FlattenOptions::default(),
    )
}

#[test]
fn errors() {
    let mut c = Checks(Vec::new());
    {
        let n = flat(".include missing.inc\nR1 a 0 1\n");
        c.expect(
            has_report(&n, ReportKind::Unsupported, ".include", ""),
            "missing include",
        );
    }
    {
        let n = flat("X1 a b NIX\n");
        c.expect(
            has_report(&n, ReportKind::Unsupported, "subcircuit nix", "x1"),
            "undefined subckt",
        );
    }
    {
        let n = flat(".subckt S a b\nR1 a b 1\n.ends T\nX1 n1 S\n");
        c.expect(
            has_report(&n, ReportKind::Note, ".ends t", ""),
            ".ends name mismatch",
        );
        c.expect(
            has_report(&n, ReportKind::Unsupported, "subcircuit s", "x1"),
            "port count mismatch",
        );
    }
    {
        let n = flat("B1 a 0 V=foo(v(b))\n");
        c.expect(
            has_report(&n, ReportKind::Unsupported, "function foo", "b1"),
            "unknown function",
        );
    }
    {
        let n = flat("R1 a 0 1\nr1 b 0 2\n");
        c.expect(
            has_report(&n, ReportKind::Unsupported, "name", "r1"),
            "duplicate name",
        );
    }
    {
        let n = flat("R1 gnd a 1\n.subckt S p\nR1 p gnd 1\n.ends\nX1 q S\n");
        c.expect(
            n.find("r1").is_some_and(|r| r.nodes[0] == "gnd"),
            "top-level gnd kept",
        );
        c.expect(
            n.find("r.x1.r1")
                .is_some_and(|s| s.nodes == ["q", "x1.gnd"]),
            "local gnd scoped",
        );
    }
    {
        let n = flat(
            ".model NM VDMOS(nchan Vto=1 Kp=2)\n.model N1 NMOS(level=1)\n\
             .model QN NPN(Is=1f)\nM1 d g s NM\nM2 d g s b N1 w=1u\n\
             Q1 c b e QN\nQ2 c b e sub QN 2\n.model DZ ZENER(bv=5)\n\
             D1 a b DZ\nS1 a b c d SW1 on\n.model SW1 SW(vt=1 vh=0.1)\n\
             Hm a b Vx 2\nVx a c 0\n",
        );
        let nodes = |name: &str| n.find(name).map(|e| e.nodes.len());
        c.expect(nodes("m1") == Some(3), "VDMOS 3 nodes");
        c.expect(
            n.find("m2")
                .is_some_and(|e| e.nodes.len() == 4 && e.args.len() == 3),
            "MOS 4 nodes + w=1u",
        );
        c.expect(nodes("q1") == Some(3), "BJT 3 nodes");
        c.expect(
            n.find("q2").is_some_and(|e| {
                e.nodes.len() == 4 && e.args.first().map(String::as_str) == Some("2")
            }),
            "BJT 4 nodes + area",
        );
        c.expect(
            has_report(&n, ReportKind::Unsupported, "model type zener", "d1"),
            "unsupported model type",
        );
        c.expect(
            n.models.get("nm").is_some_and(|m| m.params[0].0 == "nchan"),
            "VDMOS flag nchan",
        );
        c.expect(
            n.find("s1").is_some_and(|e| {
                e.model == "sw1" && e.args.first().map(String::as_str) == Some("on")
            }),
            "switch",
        );
        c.expect(
            n.find("hm")
                .is_some_and(|e| e.refs.first().map(String::as_str) == Some("vx")),
            "H refs",
        );
        c.expect(n.missing().len() == 1, "only the zener model is missing");
    }
    {
        // Subckt-local model with parameter, nested instance path and device reference.
        let n = flat(
            ".subckt A x params: is0=1f\n.model DL D(Is={is0})\nD1 x 0 DL\nXb x B\n\
             .subckt B y\nF1 y 0 V1 3\nV1 y z 0\nRz z 0 1\n.ends\n.ends\n\
             X1 n A is0=2f\n",
        );
        c.expect(
            n.find("d.x1.d1").is_some_and(|e| e.model == "x1:dl")
                && n.models
                    .get("x1:dl")
                    .is_some_and(|m| (m.params[0].1 - 2e-15).abs() < 1e-27),
            "local model with instance parameter",
        );
        c.expect(
            n.find("f.x1.xb.f1").is_some_and(|f| {
                f.refs.first().map(String::as_str) == Some("v.x1.xb.v1")
                    && f.nodes.first().map(String::as_str) == Some("n")
            }),
            "nested F reference",
        );
        c.expect(
            n.find("r.x1.xb.rz")
                .is_some_and(|r| r.nodes.first().map(String::as_str) == Some("x1.xb.z")),
            "nested node names",
        );
    }
    {
        // .param inside a subckt sees caller parameters (dynamic scope like numparam).
        let n = flat(
            ".param k=3\n.subckt S a params: p=2\n.param q={p*k}\nR1 a 0 {q}\n.ends\nX1 n S p=5\n",
        );
        c.expect(
            n.find("r.x1.r1")
                .is_some_and(|r| r.args.first().map(String::as_str) == Some("15")),
            "param scope q=p*k",
        );
    }
    c.finish("errors");
}
