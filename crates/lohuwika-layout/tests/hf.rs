// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#049: tool `hf`, PEEC current distribution (eval C1 to C16 and edge cases).
//!
//! References are closed formulas (Ruehli, Grover) and the `dc` solver of LoHuWiKa#036. Limits
//! come from `tests/data/hf_limits.txt` (the values of the ticket).

mod common;

use std::f64::consts::PI;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{fixture, Dir};
use lohuwika_layout::{board, config, dc, run, LayoutError, Options};
use lohuwika_math::{exp, ln, powi};
use serde_json::Value;

/// Limit `name` of `tests/data/hf_limits.txt`.
fn limit(name: &str) -> f64 {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/hf_limits.txt");
    let text = std::fs::read_to_string(path).expect("limits file");
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == name)
        .and_then(|(_, v)| v.trim().parse().ok())
        .unwrap_or_else(|| panic!("no limit {name}"))
}

static RUNS: AtomicUsize = AtomicUsize::new(0);

/// Ports of the bar: the first and the last column of cells (0.5 mm grid).
const BAR: &str = "[[dc_source]]\nname = \"in\"\nlayer = \"F.Cu\"\nfrom = [5.0, 9.5]\n\
                   to = [5.5, 10.5]\ncurrent = 1.0\n\n\
                   [[dc_sink]]\nname = \"out\"\nlayer = \"F.Cu\"\nfrom = [24.5, 9.5]\nto = [25.0, 10.5]\n";

const RETURN: &str = "[dc]\ngrid_mm = 0.5\n\n[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\n\
                      current = 1.0\n\n[[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";

const OVERLAP: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
                       [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";

/// Bars A (y = 10) and B (y = 13); B flows to +x with `same`, else to -x.
fn two_bars(same: bool) -> String {
    let (b_in, b_out) = if same {
        (
            "[5.0, 12.5]\nto = [5.5, 13.5]",
            "[24.5, 12.5]\nto = [25.0, 13.5]",
        )
    } else {
        (
            "[24.5, 12.5]\nto = [25.0, 13.5]",
            "[5.0, 12.5]\nto = [5.5, 13.5]",
        )
    };
    format!(
        "{BAR}\n[[dc_source]]\nname = \"b_in\"\nlayer = \"F.Cu\"\nfrom = {b_in}\ncurrent = 1.0\n\n\
         [[dc_sink]]\nname = \"b_out\"\nlayer = \"F.Cu\"\nfrom = {b_out}\n"
    )
}

fn options(board: &str, cfg: &str, freq: &str) -> (Dir, Options) {
    let dir = Dir::new(&format!("hf-{}", RUNS.fetch_add(1, Ordering::Relaxed)));
    let path = dir.write("lohuwika-layout.toml", cfg);
    let mut o = Options::new("hf", fixture(board));
    o.config = Some(path);
    o.freq = Some(freq.to_owned());
    o.json = true;
    (dir, o)
}

fn try_hf(board: &str, cfg: &str, freq: &str) -> Result<String, LayoutError> {
    let (_dir, o) = options(board, cfg, freq);
    run(&o).map(|out| out.stdout)
}

fn hf(board: &str, cfg: &str, freq: &str) -> Value {
    serde_json::from_str(&try_hf(board, cfg, freq).expect("hf run")).expect("json")
}

fn freqs(doc: &Value) -> &Vec<Value> {
    doc["results"]["frequencies"]
        .as_array()
        .expect("frequencies")
}

fn num(v: &Value) -> f64 {
    v.as_f64().expect("number")
}

/// Complex voltage of a port in V.
fn port_v(f: &Value, name: &str) -> (f64, f64) {
    let p = f["ports"]
        .as_array()
        .expect("ports")
        .iter()
        .find(|p| p["name"] == name)
        .expect("port");
    (
        num(&p["voltage_re_mv"]) * 1e-3,
        num(&p["voltage_im_mv"]) * 1e-3,
    )
}

/// Currents in A of the return copper (B.Cu, x segments at x = 15 mm): under the trace (within
/// `under_mm` of y = 5) and beside it, complex.
fn return_split(f: &Value) -> ((f64, f64), (f64, f64)) {
    let near = limit("under_mm");
    let (mut under, mut other) = ((0.0, 0.0), (0.0, 0.0));
    for s in f["segments"].as_array().expect("segments") {
        if s["layer"] != "B.Cu" || s["dir"] != "x" || (num(&s["x_mm"]) - 15.0).abs() > 0.3 {
            continue;
        }
        let i = (
            num(&s["current_re_ma"]) * 1e-3,
            num(&s["current_im_ma"]) * 1e-3,
        );
        let sum = if (num(&s["y_mm"]) - 5.0).abs() <= near {
            &mut under
        } else {
            &mut other
        };
        sum.0 += i.0;
        sum.1 += i.1;
    }
    (under, other)
}

fn abs(c: (f64, f64)) -> f64 {
    (c.0 * c.0 + c.1 * c.1).sqrt()
}

/// Share of the return current under the trace.
fn under_share(f: &Value) -> f64 {
    let (u, o) = return_split(f);
    abs(u) / (abs(u) + abs(o))
}

/// DC of LoHuWiKa#036 on `return_paths`: source voltage and the currents of both paths at
/// x = 15 mm, from the current density of `dc::solve`.
fn dc_reference() -> (f64, f64, f64) {
    let dir = Dir::new(&format!("hf-dc-{}", RUNS.fetch_add(1, Ordering::Relaxed)));
    let path = fixture("return_paths.kicad_pcb");
    let cfg = dir.write("lohuwika-layout.toml", RETURN);
    let cfg = config::load(Some(&cfg), &path).expect("config").dc;
    let (b, _) = board::read(&path).expect("board");
    let s = dc::solve(&b, &cfg, None).expect("dc");
    let g = &s.grid;
    let l = g.layer("B.Cu").expect("B.Cu");
    let (ix, _) = g.cell_of((15.1, 0.0));
    let (mut under, mut other) = (0.0, 0.0);
    for iy in 0..g.ny {
        let c = g.index(l, ix, iy);
        if s.jx[c].is_nan() {
            continue;
        }
        let i = s.jx[c] * g.h * g.thickness_mm[l];
        if (g.centre(ix, iy).1 - 5.0).abs() <= limit("under_mm") {
            under += i;
        } else {
            other += i;
        }
    }
    let v = s
        .ports
        .iter()
        .find(|p| p.name == "in")
        .expect("in")
        .voltage_v;
    (v, under, other)
}

fn within(x: f64, want: f64, rel: f64) -> bool {
    ((x - want) / want).abs() <= rel
}

#[test]
fn c1_bar_self_inductance_equals_ruehli() {
    let doc = hf("bar.kicad_pcb", BAR, "1e6");
    let f = &freqs(&doc)[0];
    let (_, vi) = port_v(f, "in");
    let l = vi / (2.0 * PI * 1e6);
    // The copper between the centres of the port columns: 19.5 mm × 1 mm × 35 µm.
    let (len, w, t): (f64, f64, f64) = (19.5e-3, 1e-3, 35e-6);
    let ruehli = 2e-7 * len * (ln(2.0 * len / (w + t)) + 0.5 + 0.2235 * (w + t) / len);
    assert!(
        within(l, ruehli, limit("inductance_relative")),
        "{l} {ruehli}"
    );
    // A wrong inductance, the bar with only one cell row, is found.
    assert!(!within(2.0 * l, ruehli, limit("inductance_relative")));
}

/// Mutual inductance of the two bars from two runs: B in the same and in the other direction.
fn mutual() -> f64 {
    let v = |same: bool| {
        port_v(
            &freqs(&hf("two_bars.kicad_pcb", &two_bars(same), "1e6"))[0],
            "in",
        )
        .1
    };
    (v(true) - v(false)) / 2.0 / (2.0 * PI * 1e6)
}

#[test]
fn c2_mutual_inductance_of_two_bars_equals_grover() {
    let m = mutual();
    // Grover: two filaments l long at the geometric mean distance g of two thin strips w wide,
    // d apart: ln g = ln d - (w/d)²/12 - (w/d)⁴/60 - (w/d)⁶/168.
    let (l, d, w): (f64, f64, f64) = (19.5e-3, 3e-3, 1e-3);
    let q: f64 = w / d;
    let g = d * exp(-(powi(q, 2) / 12.0 + powi(q, 4) / 60.0 + powi(q, 6) / 168.0));
    let grover = 2e-7
        * l
        * (ln(l / g + (1.0 + l * l / (g * g)).sqrt()) - (1.0 + g * g / (l * l)).sqrt() + g / l);
    assert!(
        within(m, grover, limit("inductance_relative")),
        "{m} {grover}"
    );
    // Without the geometric mean distance (centre lines as filaments 1 mm closer) it is found.
    let d: f64 = 2e-3;
    let near = 2e-7
        * l
        * (ln(l / d + (1.0 + l * l / (d * d)).sqrt()) - (1.0 + d * d / (l * l)).sqrt() + d / l);
    assert!(!within(m, near, limit("inductance_relative")));
}

#[test]
fn c4_c6_low_frequencies_split_as_dc() {
    let (v_dc, under_dc, other_dc) = dc_reference();
    let doc = hf("return_paths.kicad_pcb", RETURN, "1e-3,1e3");
    let rel = limit("dc_relative");
    for f in freqs(&doc) {
        let (u, o) = return_split(f);
        let (vr, _) = port_v(f, "in");
        assert!(
            within(u.0, under_dc, rel),
            "{} {u:?} {under_dc}",
            f["freq_hz"]
        );
        assert!(
            within(o.0, other_dc, rel),
            "{} {o:?} {other_dc}",
            f["freq_hz"]
        );
        assert!(within(vr, v_dc, rel), "{vr} {v_dc}");
    }
    // The DC split is by resistance: far from the high-frequency share.
    let share = under_dc / (under_dc + other_dc);
    assert!(share < limit("under_share") - 0.1, "{share}");
}

#[test]
fn c5_c12_high_frequency_returns_under_the_trace() {
    let doc = hf("return_paths.kicad_pcb", RETURN, "1e6,1e7");
    let (f6, f7) = (&freqs(&doc)[0], &freqs(&doc)[1]);
    assert!(
        under_share(f7) >= limit("under_share"),
        "{}",
        under_share(f7)
    );
    // C12: complex current per segment, |J| and phase per cell, current per port, freq_hz.
    assert_eq!(num(&f6["freq_hz"]), 1e6);
    let segments = f6["segments"].as_array().expect("segments");
    assert_eq!(
        segments.len() as f64,
        num(&doc["results"]["grid"]["segments"])
    );
    assert!(segments
        .iter()
        .any(|s| num(&s["current_im_ma"]).abs() > 1.0));
    let cells = f6["cells"].as_array().expect("cells");
    assert!(cells
        .iter()
        .all(|c| c["j_a_mm2"].is_number() && c["phase_deg"].is_number()));
    // The phase of the current differs between the two paths.
    let phases: Vec<f64> = cells
        .iter()
        .filter(|c| c["layer"] == "B.Cu" && num(&c["j_a_mm2"]) > 0.5)
        .map(|c| num(&c["phase_deg"]))
        .collect();
    let spread = phases.iter().cloned().fold(f64::MIN, f64::max)
        - phases.iter().cloned().fold(f64::MAX, f64::min);
    assert!(spread > 1.0, "{spread}");
    let ports = f6["ports"].as_array().expect("ports");
    assert_eq!(ports.len(), 2);
    for p in ports {
        for k in [
            "current_ma",
            "current_re_ma",
            "current_im_ma",
            "current_phase_deg",
            "voltage_re_mv",
            "voltage_im_mv",
        ] {
            assert!(p[k].is_number(), "{k}");
        }
    }
    // The sink takes the 1 A of the source (KCL over the complex currents).
    assert!((num(&ports[1]["current_re_ma"]) - 1000.0).abs() < 1e-3);
    assert!(num(&ports[1]["current_im_ma"]).abs() < 1e-3);
}

#[test]
fn c7_too_fine_grid_stops_before_the_matrix() {
    let start = std::time::Instant::now();
    let e =
        try_hf("peec_large.kicad_pcb", "[hf]\npeec_grid_mm = 0.01\n", "1e6").expect_err("error");
    // 1e8 cells of 0.01 mm: 2e8 segments, matrices of 6.4e17 bytes; the grid of 1.13 mm fits.
    assert_eq!(
        e.to_string(),
        "error E0950: PEEC matrix needs 640000002.4 GB (limit 4 GB); raise peec_grid_mm to at least 1.13 mm"
    );
    assert_eq!(e.exit, 1);
    assert!(start.elapsed().as_secs() < 5);
    // The default grid needs about 100 GB too (rd.md); the hint of the message fits.
    let e = try_hf("peec_large.kicad_pcb", "", "1e6").expect_err("error");
    assert!(
        e.to_string()
            .starts_with("error E0950: PEEC matrix needs 102.4"),
        "{e}"
    );
    assert!(
        e.to_string()
            .ends_with("raise peec_grid_mm to at least 1.13 mm"),
        "{e}"
    );
    // At frequency 0 no matrix is needed: the DC path runs, here without a source.
    let e = try_hf("peec_large.kicad_pcb", "", "0").expect_err("error");
    assert_eq!(e.code, "E0903");
}

/// LoHuWiKa#350: the key of `hf` is `peec_grid_mm`, also when `dc` refuses its grid. The text of
/// `layout dc` stays (`dc.rs`, `c9_too_fine_grid_is_e0901`).
#[test]
fn a_grid_that_dc_refuses_names_the_key_of_hf() {
    let fine = format!("[hf]\npeec_grid_mm = 0.0001\n\n{OVERLAP}");
    let e = try_hf("strip.kicad_pcb", &fine, "0").expect_err("error");
    assert_eq!(
        (e.to_string().as_str(), e.exit),
        (
            "error E0901: grid has 120000000000 cells; raise peec_grid_mm",
            1
        )
    );
}

#[test]
fn c8_overlapping_segments_give_the_warning() {
    let doc = hf("peec_overlap.kicad_pcb", OVERLAP, "1e6");
    let w: Vec<&str> = doc["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let warn: Vec<&&str> = w
        .iter()
        .filter(|w| w.starts_with("PEEC matrix ill-conditioned (cond "))
        .collect();
    assert_eq!(warn.len(), 1, "{w:?}");
    assert!(warn[0].ends_with("); results may be inaccurate"));
    let cond = doc["results"]["grid"]["inductance_condition"]
        .as_f64()
        .unwrap_or(f64::INFINITY);
    assert!(cond > limit("condition"), "{cond}");
    // The currents stay finite: R keeps the impedance matrix regular.
    let f = &freqs(&doc)[0];
    assert!(port_v(f, "in").0.is_finite());
}

#[test]
fn c10_negative_frequency_is_e0951() {
    for freq in ["-5", "1e6,-5", "log:-1:10:2"] {
        let e = try_hf("return_paths.kicad_pcb", RETURN, freq).expect_err("error");
        assert_eq!(
            e.to_string(),
            "error E0951: frequency must be >= 0 Hz",
            "{freq}"
        );
        assert_eq!(e.exit, 1);
    }
}

#[test]
fn c14_log_list_gives_one_result_per_point() {
    let doc = hf("bar.kicad_pcb", BAR, "log:1e3:1e6:1");
    let f: Vec<f64> = freqs(&doc).iter().map(|f| num(&f["freq_hz"])).collect();
    assert_eq!(f, [1e3, 1e4, 1e5, 1e6]);
    // The impedance rises with the frequency.
    let im: Vec<f64> = freqs(&doc).iter().map(|f| port_v(f, "in").1).collect();
    assert!(im.windows(2).all(|w| w[1] > 5.0 * w[0]), "{im:?}");
}

#[test]
fn frequency_0_is_the_dc_result() {
    let (v_dc, under_dc, other_dc) = dc_reference();
    let doc = hf("return_paths.kicad_pcb", RETURN, "0");
    let f = &freqs(&doc)[0];
    let (u, o) = return_split(f);
    // Equal up to the written precision: 4 decimals of mA and mV, each path is two segments.
    let written = 0.5e-7;
    let (du, dz) = ((u.0 - under_dc).abs(), (o.0 - other_dc).abs());
    assert!(
        du <= 2.0 * written && dz <= 2.0 * written,
        "{u:?} {o:?} {under_dc} {other_dc}"
    );
    assert_eq!(u.1, 0.0);
    let (vr, vi) = port_v(f, "in");
    assert!((vr - v_dc).abs() <= written && vi == 0.0, "{vr} {v_dc}");
    // No PEEC solve: no condition number.
    assert_eq!(doc["results"]["grid"]["inductance_condition"], Value::Null);
}

#[test]
fn unreadable_frequency_lists_are_e0952() {
    let text = |f: &str| {
        format!(
            "error E0952: cannot read --freq '{f}'; use a list of frequencies in Hz or \
             log:<from>:<to>:<per_decade>"
        )
    };
    for freq in [
        "",
        "abc",
        "1e6,x",
        "log:1e3:1e6",
        "log:1e3:1e6:0",
        "log:1e6:1e3:2",
        "log:0:1e3:2",
        "inf",
    ] {
        let e = try_hf("bar.kicad_pcb", BAR, freq).expect_err("error");
        assert_eq!(e.to_string(), text(freq), "{freq}");
        assert_eq!(e.exit, 1);
    }
    let e = try_hf("bar.kicad_pcb", BAR, "log:1:1e12:100").expect_err("error");
    assert_eq!(
        e.to_string(),
        "error E0952: --freq gives 1201 frequencies (limit 1000)"
    );
}

#[test]
fn freq_belongs_to_hf_and_hf_needs_it() {
    let mut o = Options::new("dc", fixture("bar.kicad_pcb"));
    o.freq = Some("1e6".to_owned());
    let e = run(&o).expect_err("error");
    // TC-047-1: `field` takes `--freq` too (LoHuWiKa#047 R1); the message names both tools.
    assert_eq!(
        e.to_string(),
        "error E0706: --freq is an option of the tools hf and field, not 'dc'"
    );
    assert_eq!(e.exit, 2);
    let e = run(&Options::new("hf", fixture("bar.kicad_pcb"))).expect_err("error");
    assert_eq!(e.to_string(), "error E0706: hf needs --freq <list>");
    assert_eq!(e.exit, 2);
}

#[test]
fn hf_config_section() {
    // A coarser grid: fewer segments.
    let doc = hf(
        "bar.kicad_pcb",
        &format!("[hf]\npeec_grid_mm = 1.0\n\n{BAR}"),
        "1e6",
    );
    assert_eq!(num(&doc["results"]["grid"]["peec_grid_mm"]), 1.0);
    for (text, code, start, end) in [
        (
            "[hf]\npeec_grid_mm = 0\n",
            "E0705",
            "invalid config ",
            "lohuwika-layout.toml:2: peec_grid_mm must be a number > 0",
        ),
        (
            "[hf]\ngrid_mm = 1\n",
            "E0702",
            "unknown key 'grid_mm' in ",
            "lohuwika-layout.toml:2",
        ),
    ] {
        let e = try_hf("bar.kicad_pcb", text, "1e6").expect_err("error");
        assert_eq!(e.code, code);
        assert!(
            e.message.starts_with(start) && e.message.ends_with(end),
            "{e}"
        );
    }
}

mod speed_medium {
    use super::*;

    // Measured 2026-12-26, release, median of 3: c9_c15 3.2 s, the decade 6.9 s.
    #[test]
    fn c9_c15_same_input_same_output_without_warnings() {
        let a = try_hf("return_paths.kicad_pcb", RETURN, "1e7").expect("first");
        let b = try_hf("return_paths.kicad_pcb", RETURN, "1e7").expect("second");
        assert_eq!(a, b);
        // C15: default peec_grid_mm, no E0950 and no warning.
        let doc: Value = serde_json::from_str(&a).expect("json");
        assert_eq!(doc["warnings"], Value::Array(Vec::new()));
        assert_eq!(num(&doc["results"]["grid"]["peec_grid_mm"]), 0.5);
        let cond = num(&doc["results"]["grid"]["inductance_condition"]);
        assert!(cond < limit("condition"), "{cond}");
    }

    #[test]
    fn mutual_coupling_carries_the_return_current() {
        // Over a whole decade the share under the trace rises from the DC split to the HF split.
        let doc = hf("return_paths.kicad_pcb", RETURN, "log:1e3:1e7:2");
        let shares: Vec<f64> = freqs(&doc).iter().map(under_share).collect();
        assert!(shares.windows(2).all(|w| w[1] >= w[0] - 1e-6), "{shares:?}");
        assert!(shares[0] < 0.8 && shares[shares.len() - 1] > limit("under_share"));
    }
}
