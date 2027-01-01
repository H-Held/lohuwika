// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#047: `field --freq`, HF return current, near field and EMC hotspots (eval C1 to C16 and
//! edge cases).
//!
//! References: the closed Biot-Savart formula of a finite straight conductor in its textbook form
//! (angles to both ends), the geometry of the fixtures (`tests/fixtures/make_emc.py`) and the `dc`
//! view of the same run. The view data are read from the HTML without a browser; the browser
//! check of the page is `field::t047_viewer_switches_frequency_dc_and_near_field`. Limits come
//! from `tests/data/emc_limits.txt` (the values of the ticket).

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{fixture, Dir};
use lohuwika_layout::dc::raster::DEFAULT_THICKNESS_MM;
use lohuwika_layout::{run, LayoutError, Options};
use serde_json::Value;

/// Limit `name` of `tests/data/emc_limits.txt`.
fn limit(name: &str) -> f64 {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/emc_limits.txt");
    let text = std::fs::read_to_string(path).expect("limits file");
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == name)
        .and_then(|(_, v)| v.trim().parse().ok())
        .unwrap_or_else(|| panic!("no limit {name}"))
}

/// Ports of `line`: the cell columns at x = 5 to 5.5 and 24.5 to 25 of the track (0.5 mm grid).
const LINE: &str = "[[dc_source]]\nname = \"in\"\nlayer = \"F.Cu\"\nfrom = [5.0, 9.5]\n\
                    to = [5.5, 10.0]\ncurrent = 1.0\n\n[[dc_sink]]\nname = \"out\"\n\
                    layer = \"F.Cu\"\nfrom = [24.5, 9.5]\nto = [25.0, 10.0]\n";
/// Centres of the port cells of `line`: the current flows from x = 5.25 to 24.75 at y = 9.75.
const LINE_ENDS: (f64, f64, f64) = (5.25, 24.75, 9.75);

/// `slot_cross`, `slot_plain`, `return_detour`: 1 A into the track at J1, back through R1 and the
/// plane to J3; PEEC grid 1 mm.
const PLANE: &str = "[dc]\ngrid_mm = 0.5\n\n[hf]\npeec_grid_mm = 1.0\n\n\
    [[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
    [[dc_sink]]\nname = \"out\"\npad = \"J3.1\"\n\n\
    [[dc_element]]\nname = \"R1\"\npads = [\"J2.1\", \"J4.1\"]\nresistance = 1.0\n";

/// `layer_change`, `layer_change_gnd`, `return_paths`: J1 to J2.
const TWO_PADS: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
                        [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";

static RUNS: AtomicUsize = AtomicUsize::new(0);

struct Run {
    dir: Dir,
    opts: Options,
}

impl Run {
    fn new(board: &str, cfg: &str, freq: Option<&str>) -> Self {
        let dir = Dir::new(&format!("emc-{}", RUNS.fetch_add(1, Ordering::Relaxed)));
        let path = dir.write("lohuwika-layout.toml", cfg);
        let mut opts = Options::new("field", fixture(board));
        opts.config = Some(path);
        opts.freq = freq.map(str::to_owned);
        opts.json = true;
        opts.view = Some(dir.path().join("view.html"));
        Self { dir, opts }
    }

    fn html_path(&self) -> PathBuf {
        self.dir.path().join("view.html")
    }

    fn try_run(&self) -> Result<String, LayoutError> {
        run(&self.opts).map(|o| o.stdout)
    }

    /// JSON and HTML.
    fn go(&self) -> (Value, String) {
        let out = self.try_run().expect("field run");
        let html = std::fs::read_to_string(self.html_path()).expect("view");
        (serde_json::from_str(&out).expect("JSON"), html)
    }
}

fn data(html: &str) -> Value {
    let start = r#"<script type="application/json" id="data">"#;
    let a = html.find(start).expect("data element") + start.len();
    let b = a + html[a..].find("</script>").expect("end of data");
    serde_json::from_str(&html[a..b]).expect("data JSON")
}

fn b64(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64: {c}"),
    };
    let mut out = Vec::new();
    for ch in s.as_bytes().chunks(4) {
        let pad = ch.iter().filter(|c| **c == b'=').count();
        let n = ch
            .iter()
            .map(|c| if *c == b'=' { 0 } else { u32::from(val(*c)) })
            .fold(0u32, |a, v| (a << 6) | v);
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    out
}

fn f32s(v: &Value) -> Vec<f64> {
    b64(v.as_str().expect("base64"))
        .chunks(4)
        .map(|c| f64::from(f32::from_le_bytes(c.try_into().expect("4 bytes"))))
        .collect()
}

fn i32s(v: &Value) -> Vec<i32> {
    b64(v.as_str().expect("base64"))
        .chunks(4)
        .map(|c| i32::from_le_bytes(c.try_into().expect("4 bytes")))
        .collect()
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

/// The HF grid and one view of the viewer data.
struct HfView {
    origin: (f64, f64),
    h: f64,
    nx: usize,
    ny: usize,
    state: Vec<i32>,
    label: String,
    jx: Vec<f64>,
    jy: Vec<f64>,
    hmap: Vec<f64>,
}

impl HfView {
    fn of(html: &str, label: &str) -> Self {
        let d = data(html);
        let f = &d["hf"];
        let v = f["views"]
            .as_array()
            .expect("views")
            .iter()
            .find(|v| v["label"] == label)
            .unwrap_or_else(|| panic!("no view {label}"));
        Self {
            origin: (num(&f["origin"][0]), num(&f["origin"][1])),
            h: num(&f["h"]),
            nx: f["nx"].as_u64().expect("nx") as usize,
            ny: f["ny"].as_u64().expect("ny") as usize,
            state: i32s(&f["state"]),
            label: label.to_owned(),
            jx: f32s(&v["jx"]),
            jy: f32s(&v["jy"]),
            hmap: f32s(&v["hmap"]),
        }
    }

    fn centre(&self, ix: usize, iy: usize) -> (f64, f64) {
        (
            self.origin.0 + (ix as f64 + 0.5) * self.h,
            self.origin.1 + (iy as f64 + 0.5) * self.h,
        )
    }

    fn j(&self, c: usize) -> f64 {
        self.jx[c].hypot(self.jy[c])
    }

    /// y of the largest |J| of layer `l` in the column at `x`.
    fn column_max_y(&self, l: usize, x: f64) -> f64 {
        let ix = ((x - self.origin.0) / self.h).floor() as usize;
        let (mut best, mut y) = (0.0, f64::NAN);
        for iy in 0..self.ny {
            let c = l * self.nx * self.ny + iy * self.nx + ix;
            if self.state[c] == 1 && self.j(c) > best {
                best = self.j(c);
                y = self.centre(ix, iy).1;
            }
        }
        y
    }

    /// |H| at the cell centre that contains `p`.
    fn h_at(&self, p: (f64, f64)) -> f64 {
        let ix = ((p.0 - self.origin.0) / self.h).floor() as usize;
        let iy = ((p.1 - self.origin.1) / self.h).floor() as usize;
        self.hmap[iy * self.nx + ix]
    }

    /// Centres of the cells with current (free copper with |J| > 0, all layers).
    fn carrying(&self) -> Vec<(f64, f64)> {
        let per = self.nx * self.ny;
        (0..self.state.len())
            .filter(|c| self.state[*c] == 1 && self.j(*c) > 0.0)
            .map(|c| self.centre((c % per) % self.nx, (c % per) / self.nx))
            .collect()
    }
}

fn frequency(doc: &Value, f: f64) -> &Value {
    doc["results"]["hf"]["frequencies"]
        .as_array()
        .expect("frequencies")
        .iter()
        .find(|x| num(&x["freq_hz"]) == f)
        .unwrap_or_else(|| panic!("no frequency {f}"))
}

fn hotspots<'a>(doc: &'a Value, f: f64, kind: &str) -> Vec<&'a Value> {
    frequency(doc, f)["hotspots"]
        .as_array()
        .expect("hotspots")
        .iter()
        .filter(|h| h["kind"] == kind)
        .collect()
}

fn pos(h: &Value) -> (f64, f64) {
    (num(&h["x_mm"]), num(&h["y_mm"]))
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Distance of `p` to the segment from `a` to `b`.
fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    dist(p, (a.0 + t * dx, a.1 + t * dy))
}

/// |H| in A/m of 1 A in a straight conductor from `x1` to `x2` (mm, on one line) at distance `d`
/// mm from the line, the foot point at `x0`: `H = I / (4π d) · (sin θ2 − sin θ1)`.
fn finite_wire(x1: f64, x2: f64, x0: f64, d: f64) -> f64 {
    let sin = |s: f64| s / (s * s + d * d).sqrt();
    1.0 / (4.0 * std::f64::consts::PI * d * 1e-3) * (sin(x2 - x0) - sin(x1 - x0))
}

/// Near-field check of C3 at height `height` (mm above the copper): the view value above the
/// middle of `line` and the reference.
fn line_field(height: f64, unsquared: bool) -> (f64, f64) {
    let cfg = format!("[field]\nnearfield_mm = {height}\n\n{LINE}");
    let (_, html) = Run::new("line.kicad_pcb", &cfg, Some("1e6")).go();
    let v = HfView::of(&html, "1 MHz");
    let (x1, x2, y) = LINE_ENDS;
    // Grid point next to the middle; the filament is at the centre of the copper.
    let p = ((x1 + x2) / 2.0 - v.h / 2.0, y);
    let p = v.centre(
        ((p.0 - v.origin.0) / v.h).floor() as usize,
        ((p.1 - v.origin.1) / v.h).floor() as usize,
    );
    let d = height + DEFAULT_THICKNESS_MM / 2.0;
    let want = if unsquared {
        // C4: the distance not squared under the root.
        let sin = |s: f64| s / (s * s + d).sqrt();
        1.0 / (4.0 * std::f64::consts::PI * d * 1e-3) * (sin(x2 - p.0) - sin(x1 - p.0))
    } else {
        finite_wire(x1, x2, p.0, d)
    };
    (v.h_at(p), want)
}

fn close(got: f64, want: f64, rel: f64) -> bool {
    (got - want).abs() <= rel * want.abs()
}

#[test]
fn c1_c2_return_detour_follows_the_trace_only_at_high_frequency() {
    let (doc, html) = Run::new("return_detour.kicad_pcb", PLANE, Some("1e7")).go();
    let near = limit("under_mm");
    // C1: the 10 MHz view; in the middle of the long side the return on B.Cu peaks under the
    // track (y = 3.5), not on the short way (y = 12.5).
    let f = HfView::of(&html, "10 MHz");
    assert_eq!(f.label, "10 MHz");
    let y = f.column_max_y(1, 11.0);
    assert!((y - 3.5).abs() <= near, "10 MHz: maximum at y = {y}");
    // C2: the DC view of the same file: the resistive split peaks on the short way.
    let dc = HfView::of(&html, "DC");
    let y = dc.column_max_y(1, 11.0);
    assert!((y - 3.5).abs() > near, "DC: maximum at y = {y}");
    assert!((y - 12.5).abs() <= near, "DC: maximum at y = {y}");
    // The JSON has the frequency and no return path hotspot there.
    assert!(hotspots(&doc, 1e7, "return path").is_empty());
}

#[test]
fn c11_frequency_close_to_zero_equals_the_dc_view() {
    let (_, html) = Run::new("return_detour.kicad_pcb", PLANE, Some("1e-3,1e7")).go();
    let rel = limit("dc_relative");
    let dc = HfView::of(&html, "DC");
    let differs = |label: &str| {
        let f = HfView::of(&html, label);
        let jmax = dc
            .jx
            .iter()
            .zip(&dc.jy)
            .map(|(x, y)| x.hypot(*y))
            .fold(0.0, f64::max);
        let hmax = dc.hmap.iter().copied().fold(0.0, f64::max);
        let j = (0..dc.jx.len())
            .filter(|c| (f.jx[*c] - dc.jx[*c]).hypot(f.jy[*c] - dc.jy[*c]) > rel * jmax)
            .count();
        let h = (0..dc.hmap.len())
            .filter(|k| (f.hmap[*k] - dc.hmap[*k]).abs() > rel * hmax)
            .count();
        (j, h)
    };
    assert_eq!(differs("0.001 Hz"), (0, 0));
    // Negative: at 10 MHz the toggle shows another picture.
    let (j, h) = differs("10 MHz");
    assert!(j > 0 && h > 0, "{j} cells, {h} points");
}

#[test]
fn c3_near_field_above_a_straight_track_equals_biot_savart() {
    let rel = limit("biot_savart_relative");
    for height in [1.0, 2.5] {
        let (got, want) = line_field(height, false);
        assert!(close(got, want, rel), "{height} mm: {got} A/m, want {want}");
    }
    // Default height 1 mm: same value as with nearfield_mm = 1.
    let (_, html) = Run::new("line.kicad_pcb", LINE, Some("1e6")).go();
    let v = HfView::of(&html, "1 MHz");
    let (got, _) = line_field(1.0, false);
    assert_eq!(v.h_at((14.75, 9.75)), got);
}

#[test]
fn c4_unsquared_distance_is_found_by_the_c3_check() {
    // The C3 comparison with the formula that does not square the distance fails: the check
    // finds this wrong implementation (also done once in the code, see SUMMARY.md).
    let rel = limit("biot_savart_relative");
    let (got, wrong) = line_field(2.5, true);
    assert!(!close(got, wrong, rel), "{got} A/m against {wrong}");
}

#[test]
fn c5_slot_crossing_is_a_hotspot_with_position() {
    let (doc, _) = Run::new("slot_cross.kicad_pcb", PLANE, Some("1e7")).go();
    let slots = hotspots(&doc, 1e7, "slot crossing");
    assert_eq!(slots.len(), 1, "{slots:?}");
    let s = slots[0];
    let (x, y) = pos(s);
    // Slot from x = 11 to 13 in the plane, track at y = 7.5.
    assert!((11.0..=13.0).contains(&x) && y == 7.5, "{x}, {y}");
    assert_eq!(
        (&s["layer"], &s["plane_layer"], &s["net"], &s["plane_net"]),
        (
            &Value::from("F.Cu"),
            &Value::from("B.Cu"),
            &Value::from("SIG"),
            &Value::from("GND")
        )
    );
    // The return current goes round the slot: return path hotspots next to it.
    let back = hotspots(&doc, 1e7, "return path");
    assert!(!back.is_empty());
    for b in back {
        let (bx, _) = pos(b);
        assert!((bx - 12.0).abs() <= limit("under_mm") + 1.0, "{b}");
        assert!(num(&b["return_share"]) < 0.5, "{b}");
    }
}

#[test]
fn c6_plane_without_slot_has_no_hotspot_there() {
    let (doc, _) = Run::new("slot_plain.kicad_pcb", PLANE, Some("1e7")).go();
    assert!(hotspots(&doc, 1e7, "slot crossing").is_empty());
    assert!(hotspots(&doc, 1e7, "return path").is_empty());
    assert!(hotspots(&doc, 1e7, "layer change").is_empty());
}

#[test]
fn c8_empty_frequency_list_is_e0944_and_writes_nothing() {
    for text in ["", " ", ",", " , "] {
        let r = Run::new("line.kicad_pcb", LINE, Some(text));
        let e = r.try_run().expect_err("error");
        assert_eq!(e.to_string(), "error E0944: no frequency given");
        assert_eq!(e.exit, 1);
        assert!(!r.html_path().exists());
    }
}

#[test]
fn c9_near_field_height_must_be_above_the_copper() {
    for h in ["0", "0.0", "-1", "-0.5"] {
        let r = Run::new(
            "line.kicad_pcb",
            &format!("[field]\nnearfield_mm = {h}\n\n{LINE}"),
            Some("1e6"),
        );
        let e = r.try_run().expect_err("error");
        assert_eq!(
            e.to_string(),
            "error E0943: near-field height must be > 0 mm above the copper"
        );
        assert_eq!(e.exit, 1);
        assert!(!r.html_path().exists());
    }
    // The height is a value of `--freq` only: the DC tool runs.
    let r = Run::new(
        "line.kicad_pcb",
        &format!("[field]\nnearfield_mm = 0\n\n{LINE}"),
        None,
    );
    assert!(r.try_run().is_ok());
    // Not a number: config error with file and line.
    let r = Run::new(
        "line.kicad_pcb",
        &format!("[field]\nnearfield_mm = \"high\"\n\n{LINE}"),
        Some("1e6"),
    );
    let e = r.try_run().expect_err("error");
    assert_eq!(e.code, "E0705");
    assert!(
        e.message.ends_with("nearfield_mm must be a number in mm"),
        "{e}"
    );
    // A small height above 0 is fine.
    let r = Run::new(
        "line.kicad_pcb",
        &format!("[field]\nnearfield_mm = 0.01\n\n{LINE}"),
        Some("1e6"),
    );
    let (doc, _) = r.go();
    assert_eq!(num(&doc["results"]["hf"]["nearfield_height_mm"]), 0.01);
}

#[test]
fn c10_errors_of_049_pass_through_and_no_view_is_written() {
    let r = Run::new("line.kicad_pcb", LINE, Some("-5"));
    let e = r.try_run().expect_err("error");
    assert_eq!(e.to_string(), "error E0951: frequency must be >= 0 Hz");
    assert_eq!(e.exit, 1);
    assert!(!r.html_path().exists());
    // Size guard of 049.
    let cfg = PLANE.replace("peec_grid_mm = 1.0", "peec_grid_mm = 0.01");
    let r = Run::new("slot_cross.kicad_pcb", &cfg, Some("1e6"));
    let e = r.try_run().expect_err("error");
    assert_eq!(e.code, "E0950");
    assert!(
        e.to_string().starts_with("error E0950: PEEC matrix needs "),
        "{e}"
    );
    assert!(!r.html_path().exists());
    // Unreadable list.
    let r = Run::new("line.kicad_pcb", LINE, Some("ten"));
    assert_eq!(r.try_run().expect_err("error").code, "E0952");
    assert!(!r.html_path().exists());
}

#[test]
fn c12_signal_via_without_ground_via_is_a_layer_change() {
    let (doc, _) = Run::new("layer_change.kicad_pcb", TWO_PADS, Some("1e7")).go();
    let l = hotspots(&doc, 1e7, "layer change");
    assert_eq!(l.len(), 1, "{l:?}");
    assert_eq!(pos(l[0]), (10.25, 5.25));
    assert_eq!(
        (
            &l[0]["from_layer"],
            &l[0]["to_layer"],
            &l[0]["net"],
            &l[0]["via"]
        ),
        (
            &Value::from("F.Cu"),
            &Value::from("B.Cu"),
            &Value::from("SIG"),
            &Value::from(0)
        )
    );
    assert!(l[0]["nearest_return_via_mm"].is_null());
    assert!(close(num(&l[0]["current_ma"]), 1000.0, 1e-6));
}

#[test]
fn c13_ground_via_close_by_gives_no_layer_change() {
    let (doc, _) = Run::new("layer_change_gnd.kicad_pcb", TWO_PADS, Some("1e7")).go();
    assert!(hotspots(&doc, 1e7, "layer change").is_empty());
}

#[test]
fn c14_c15_near_field_maxima_lie_over_the_current() {
    let (doc, html) = Run::new("line.kicad_pcb", LINE, Some("1e6")).go();
    let near = hotspots(&doc, 1e6, "near field");
    assert!(!near.is_empty());
    // C14: the largest maximum is within near_max_mm of the track.
    let (x1, x2, y) = LINE_ENDS;
    let d = seg_dist(pos(near[0]), (x1, y), (x2, y));
    assert!(d <= limit("near_max_mm"), "{}: {d} mm", near[0]);
    // Its value is the largest |H| of the run.
    let f = frequency(&doc, 1e6);
    assert_eq!(num(&near[0]["h_a_m"]), num(&f["max_h_a_m"]));
    // C15: none farther than near_far_mm from copper with current, also on the other boards.
    let far = limit("near_far_mm");
    let check = |doc: &Value, html: &str, f: f64, label: &str| {
        let cu = HfView::of(html, label).carrying();
        for h in hotspots(doc, f, "near field") {
            let d = cu
                .iter()
                .map(|c| dist(*c, pos(h)))
                .fold(f64::INFINITY, f64::min);
            assert!(d <= far, "{label}: {h}: {d} mm from copper with current");
        }
    };
    check(&doc, &html, 1e6, "1 MHz");
    for board in ["slot_cross.kicad_pcb", "return_detour.kicad_pcb"] {
        let (doc, html) = Run::new(board, PLANE, Some("0,1e7")).go();
        check(&doc, &html, 1e7, "10 MHz");
        check(&doc, &html, 0.0, "0 Hz");
    }
}

#[test]
fn default_list_and_views_of_r1() {
    let (doc, html) = Run::new("line.kicad_pcb", LINE, Some("default")).go();
    let f: Vec<f64> = doc["results"]["hf"]["frequencies"]
        .as_array()
        .expect("frequencies")
        .iter()
        .map(|x| num(&x["freq_hz"]))
        .collect();
    assert_eq!(f, [1e3, 1e6, 1e7, 1e8]);
    let labels: Vec<String> = data(&html)["hf"]["views"]
        .as_array()
        .expect("views")
        .iter()
        .map(|v| v["label"].as_str().expect("label").to_owned())
        .collect();
    assert_eq!(labels, ["DC", "1 kHz", "1 MHz", "10 MHz", "100 MHz"]);
    // Every view holds one value per cell and point.
    let d = data(&html);
    let (nx, ny) = (
        d["hf"]["nx"].as_u64().expect("nx"),
        d["hf"]["ny"].as_u64().expect("ny"),
    );
    for v in d["hf"]["views"].as_array().expect("views") {
        assert_eq!(f32s(&v["jx"]).len() as u64, 2 * nx * ny);
        assert_eq!(f32s(&v["hmap"]).len() as u64, nx * ny);
    }
}

#[test]
fn field_without_freq_has_no_hf_part() {
    let (doc, html) = Run::new("line.kicad_pcb", LINE, None).go();
    assert!(doc["results"].get("hf").is_none());
    assert!(data(&html).get("hf").is_none());
    // Without --view the JSON of --freq is the same as with it.
    let mut r = Run::new("line.kicad_pcb", LINE, Some("1e6"));
    let with = r.try_run().expect("with view");
    r.opts.view = None;
    assert_eq!(r.try_run().expect("without view"), with);
}

#[test]
fn freq_belongs_to_hf_and_field() {
    let mut o = Options::new("crossings", fixture("line.kicad_pcb"));
    o.freq = Some("1e6".to_owned());
    let e = run(&o).expect_err("error");
    assert_eq!(
        e.to_string(),
        "error E0706: --freq is an option of the tools hf and field, not 'crossings'"
    );
    assert_eq!(e.exit, 2);
}

/// C1 on the board of 049: at 10 MHz the return current on B.Cu peaks under the track
/// (y = 5), in the middle of the board (x = 15).
#[test]
fn c1_return_paths_maximum_under_the_trace() {
    let cfg = format!("[dc]\ngrid_mm = 0.5\n\n{TWO_PADS}");
    let (_, html) = Run::new("return_paths.kicad_pcb", &cfg, Some("1e7")).go();
    let f = HfView::of(&html, "10 MHz");
    let y = f.column_max_y(1, 15.0);
    assert!((y - 5.0).abs() <= limit("under_mm"), "maximum at y = {y}");
}

/// The track of `slot_cross` in pieces of 1.9 mm: the same hotspots as in one piece.
#[test]
fn track_in_short_pieces_has_the_hotspots_of_one_piece() {
    let (whole, _) = Run::new("slot_cross.kicad_pcb", PLANE, Some("1e7")).go();
    let (pieces, _) = Run::new("slot_pieces.kicad_pcb", PLANE, Some("1e7")).go();
    for kind in ["slot crossing", "return path"] {
        let (a, b) = (hotspots(&whole, 1e7, kind), hotspots(&pieces, 1e7, kind));
        assert!(!a.is_empty());
        assert_eq!(a.len(), b.len(), "{kind}: {a:?} {b:?}");
        for (a, b) in a.iter().zip(&b) {
            assert!(dist(pos(a), pos(b)) < 1e-6, "{kind}: {a} {b}");
        }
    }
}

/// 1 A flows through the whole diagonal track: the hotspot names 1000 mA.
#[test]
fn current_of_a_diagonal_track_is_the_port_current() {
    let (doc, _) = Run::new("slot_diagonal.kicad_pcb", PLANE, Some("1e7")).go();
    let slots = hotspots(&doc, 1e7, "slot crossing");
    assert_eq!(slots.len(), 1, "{slots:?}");
    let i = num(&slots[0]["track_current_ma"]);
    assert!(close(i, 1000.0, 1e-6), "{i} mA");
}

/// The return current changes layers through GND vias: no signal, no hotspot.
#[test]
fn return_vias_are_no_layer_change() {
    let (doc, _) = Run::new("return_vias.kicad_pcb", PLANE, Some("1e7")).go();
    let l = hotspots(&doc, 1e7, "layer change");
    assert!(l.is_empty(), "{l:?}");
}

/// Only copper of the return net closes the return path: a via of another signal does not, a
/// plated pad of the plane net does.
#[test]
fn layer_change_needs_a_via_or_plated_pad_of_the_return_net() {
    let (doc, _) = Run::new("change_other_via.kicad_pcb", TWO_PADS, Some("1e7")).go();
    let l = hotspots(&doc, 1e7, "layer change");
    assert_eq!(l.len(), 1, "{l:?}");
    assert!(l[0]["nearest_return_via_mm"].is_null(), "{}", l[0]);
    let (doc, _) = Run::new("change_gnd_pad.kicad_pcb", TWO_PADS, Some("1e7")).go();
    let l = hotspots(&doc, 1e7, "layer change");
    assert!(l.is_empty(), "{l:?}");
}

/// A plane without a port has no calculated current: one warning instead of a return path
/// interruption along every track.
#[test]
fn plane_without_a_port_is_a_warning_and_no_hotspot() {
    let (doc, _) = Run::new("slot_plain.kicad_pcb", TWO_PADS, Some("1e6,1e7")).go();
    for f in [1e6, 1e7] {
        let back = hotspots(&doc, f, "return path");
        assert!(back.is_empty(), "{back:?}");
    }
    let text = "no port on the copper of net 'GND' on B.Cu under track(s) of net 'SIG': its \
                current is not calculated, return path not checked";
    let n = doc["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .filter(|w| w.to_string().contains(text))
        .count();
    assert_eq!(n, 1, "{}", doc["warnings"]);
}

/// The near field at 0 Hz runs over the same segments: same size guard as above 0 Hz.
#[test]
fn size_guard_also_at_zero_frequency() {
    let cfg = PLANE.replace("peec_grid_mm = 1.0", "peec_grid_mm = 0.05");
    let r = Run::new("slot_cross.kicad_pcb", &cfg, Some("0"));
    assert_eq!(r.try_run().expect_err("error").code, "E0950");
    assert!(!r.html_path().exists());
}

/// Board thickness 0 in the file: the default thickness, as in the other tools.
#[test]
fn board_thickness_zero_is_the_default() {
    let run = |thickness: &str| {
        let text = std::fs::read_to_string(fixture("plane_1mm6.kicad_pcb")).expect("board");
        let changed = text.replace("(thickness 1.6)", &format!("(thickness {thickness})"));
        let mut r = Run::new("plane_1mm6.kicad_pcb", PLANE, Some("1e7"));
        r.opts.board = r.dir.write("b.kicad_pcb", &changed);
        r.go().0["results"]["hf"].clone()
    };
    assert_eq!(run("0"), run("1.6"));
}

/// LoHuWiKa#414: tracks that overlap without a common end point are one track.
#[test]
fn slot_under_an_overlapping_joint_is_found() {
    let (doc, _) = Run::new("slot_overlap.kicad_pcb", PLANE, Some("1e7")).go();
    let slots = hotspots(&doc, 1e7, "slot crossing");
    assert_eq!(slots.len(), 1, "{slots:?}");
    assert!((11.0..=13.0).contains(&pos(slots[0]).0), "{}", slots[0]);
    assert_eq!(num(&slots[0]["gap_mm"]), 2.0);
    assert!(!hotspots(&doc, 1e7, "return path").is_empty());
}

/// LoHuWiKa#414: copper of one net that touches is one conductor: an overlap longer than the track
/// is wide, the same track twice, two tracks side by side. Copper without net names is no own net.
#[test]
fn slot_under_other_forms_of_one_conductor_is_found() {
    for board in [
        "slot_long_overlap.kicad_pcb",
        "slot_twice.kicad_pcb",
        "slot_side.kicad_pcb",
        "slot_no_net.kicad_pcb",
        "slot_thin_first.kicad_pcb",
    ] {
        let (doc, _) = Run::new(board, PLANE, Some("1e7")).go();
        let slots = hotspots(&doc, 1e7, "slot crossing");
        assert!(!slots.is_empty(), "{board}");
        assert!((11.0..=13.0).contains(&pos(slots[0]).0), "{}", slots[0]);
        let back = hotspots(&doc, 1e7, "return path");
        assert!(!back.is_empty(), "{board}");
        for b in back {
            assert!((pos(b).0 - 12.0).abs() <= 3.0, "{board}: {b}");
            let i = num(&b["track_current_ma"]);
            assert!(close(i, 1000.0, 1e-6), "{board}: {i} mA");
        }
    }
    // The same track twice is one entry.
    let (doc, _) = Run::new("slot_twice.kicad_pcb", PLANE, Some("1e7")).go();
    assert_eq!(hotspots(&doc, 1e7, "slot crossing").len(), 1);
}

/// LoHuWiKa#414: a track over own copper first is still checked over the plane after it.
#[test]
fn slot_after_own_copper_is_found() {
    let (doc, _) = Run::new("own_copper.kicad_pcb", PLANE, Some("1e7")).go();
    let x: Vec<f64> = hotspots(&doc, 1e7, "slot crossing")
        .iter()
        .map(|h| pos(h).0)
        .collect();
    assert!(x.iter().any(|x| (26.0..=28.0).contains(x)), "{x:?}");
    for h in hotspots(&doc, 1e7, "return path") {
        assert!(!(4.0..20.0).contains(&pos(h).0), "{h}");
    }
    let w = doc["warnings"].to_string();
    assert!(!w.contains("no port"), "{w}");
}

/// LoHuWiKa#414: the return of a wide conductor flows under its whole width.
#[test]
fn tracks_side_by_side_over_a_full_plane_have_no_hotspot() {
    let (doc, _) = Run::new("three_tracks.kicad_pcb", PLANE, Some("1e7")).go();
    let back = hotspots(&doc, 1e7, "return path");
    assert!(back.is_empty(), "{back:?}");
}

/// LoHuWiKa#414: short tracks that cross in the plane are no reference copper without a port.
#[test]
fn tracks_that_cross_below_give_no_warning() {
    let (doc, _) = Run::new("crossings.kicad_pcb", PLANE, Some("1e7")).go();
    let w = doc["warnings"].to_string();
    assert!(!w.contains("no port"), "{w}");
}

/// LoHuWiKa#414: a pad on the track layer makes no clearance in the plane; a plated one does.
#[test]
fn only_the_clearance_of_a_pad_hides_a_gap() {
    let slots = |board: &str| {
        let (doc, _) = Run::new(board, PLANE, Some("1e7")).go();
        hotspots(&doc, 1e7, "slot crossing").len()
    };
    assert_eq!(slots("slot_pad.kicad_pcb"), 1);
    assert_eq!(slots("slanted_slot.kicad_pcb"), 1);
    assert_eq!(slots("pad_clearance.kicad_pcb"), 0);
    assert_eq!(slots("wide_clearance.kicad_pcb"), 0);
}

/// LoHuWiKa#414: a neighbour with current does not hide an interruption.
#[test]
fn hairpin_over_a_slot_has_hotspots_on_both_legs() {
    let (doc, _) = Run::new("hairpin_slot.kicad_pcb", PLANE, Some("1e7")).go();
    for kind in ["slot crossing", "return path"] {
        let y: Vec<f64> = hotspots(&doc, 1e7, kind).iter().map(|h| pos(h).1).collect();
        assert!(y.contains(&6.0) && y.contains(&9.0), "{kind}: {y:?}");
    }
    for h in hotspots(&doc, 1e7, "return path") {
        assert!((pos(h).0 - 12.0).abs() <= 3.0, "{h}");
    }
}

/// LoHuWiKa#414: a track of the plane net carries return current beside the plane.
#[test]
fn ground_track_over_its_own_plane_is_no_hotspot() {
    let (doc, _) = Run::new("ground_strap.kicad_pcb", PLANE, Some("1e7")).go();
    for kind in ["return path", "slot crossing", "layer change"] {
        let l = hotspots(&doc, 1e7, kind);
        assert!(l.iter().all(|h| h["net"] != "GND"), "{kind}: {l:?}");
    }
}

/// LoHuWiKa#414: "within 1 mm" holds for a distance of 2.2 - 1.2 mm.
#[test]
fn return_via_at_exactly_1_mm_is_within_1_mm() {
    let (doc, _) = Run::new("via_at_1mm.kicad_pcb", TWO_PADS, Some("1e7")).go();
    let l = hotspots(&doc, 1e7, "layer change");
    assert!(l.is_empty(), "{l:?}");
}

/// LoHuWiKa#414: copper without a port under a part of the track only.
#[test]
fn island_without_a_port_is_a_warning_and_no_hotspot() {
    let (doc, _) = Run::new("island.kicad_pcb", PLANE, Some("1e7")).go();
    for h in hotspots(&doc, 1e7, "return path") {
        let x = pos(h).0;
        assert!(!(10.0..20.0).contains(&x), "{h}");
    }
    let w = doc["warnings"].to_string();
    assert_eq!(
        w.matches("no port on the copper of net 'VCC'").count(),
        1,
        "{w}"
    );
}

/// Release build, median of 3 runs: 2.03 s (three runs of the board).
mod speed_medium {
    use super::*;

    #[test]
    fn c7_c16_same_input_gives_identical_html_and_json() {
        let a = Run::new("return_detour.kicad_pcb", PLANE, Some("1e7"));
        let b = Run::new("return_detour.kicad_pcb", PLANE, Some("1e7"));
        let (ja, ha) = (a.try_run().expect("a"), a.html_path());
        let (jb, hb) = (b.try_run().expect("b"), b.html_path());
        assert_eq!(ja, jb);
        let (ha, hb) = (std::fs::read(ha).expect("a"), std::fs::read(hb).expect("b"));
        assert!(ha == hb, "HTML differs");
        // C16: a change in the input is seen by the same comparison (another frequency).
        let c = Run::new("return_detour.kicad_pcb", PLANE, Some("2e7"));
        let jc = c.try_run().expect("c");
        assert_ne!(ja, jc);
        assert!(std::fs::read(c.html_path()).expect("c") != ha);
    }

    /// Release build, median of 3 runs: 13.8 s.
    ///
    /// A plane without a slot on thick boards: the return spreads with the distance to the plane
    /// (share within ±x of the centre line about 2/π · atan(x / distance)), no interruption.
    #[test]
    fn plane_under_a_thick_board_has_no_return_path_hotspot() {
        for board in ["plane_1mm6.kicad_pcb", "plane_3mm2.kicad_pcb"] {
            let (doc, _) = Run::new(board, PLANE, Some("1e7,1e8")).go();
            for f in [1e7, 1e8] {
                let back = hotspots(&doc, f, "return path");
                assert!(back.is_empty(), "{board}: {back:?}");
            }
        }
    }

    /// Release build, median of 3 runs: 2.1 s.
    ///
    /// LoHuWiKa#414: the return currents of the legs of a meander flow under their own leg in turn
    /// to the left and to the right; over a full plane none is interrupted.
    #[test]
    fn meander_over_a_full_plane_has_no_return_path_hotspot() {
        let cfg = PLANE.replace("peec_grid_mm = 1.0", "peec_grid_mm = 0.5");
        let (doc, _) = Run::new("meander.kicad_pcb", &cfg, Some("1e7")).go();
        let back = hotspots(&doc, 1e7, "return path");
        assert!(back.is_empty(), "{back:?}");
    }
}
