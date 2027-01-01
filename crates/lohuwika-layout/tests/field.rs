// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#046: current field, hotspots and viewer (eval C1 to C10 and edge cases).
//!
//! The viewer checks run the HTML in a headless browser: `LOHUWIKA_TEST_BROWSER`, else
//! Chromium, Google Chrome or Microsoft Edge from their usual places. The page runs the
//! clicks of `#test=click:<layer>:<x>:<y>;...` and writes the answers into
//! `<pre id="test-out">`.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{error, Dir};
use lohuwika_layout::{run, Options};
use serde_json::Value;

const STRIP: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
                     [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";

const FAN: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 10.0\n\n\
    [[dc_sink]]\nname = \"out1\"\npad = \"J2.1\"\n\n\
    [[dc_sink]]\nname = \"out2\"\npad = \"J3.1\"\n\n\
    [[dc_sink]]\nname = \"out3\"\npad = \"J4.1\"\n\n\
    [[dc_sink]]\nname = \"out4\"\npad = \"J5.1\"\n";

const PLANE: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 10.0\n\n\
                     [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";

const TRACKS: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 2.0\n\n\
    [[dc_sink]]\nname = \"a\"\npad = \"J2.1\"\n\n\
    [[dc_sink]]\nname = \"b\"\npad = \"J3.1\"\n";

/// `field --json` options on a copy of `board` with config `text`.
fn opts(dir: &Dir, board: &str, text: &str) -> Options {
    let b = dir.copy(board);
    dir.write("lohuwika-layout.toml", text);
    let mut o = Options::new("field", b);
    o.json = true;
    o
}

fn json(o: &Options) -> Value {
    serde_json::from_str(&run(o).expect("field run").stdout).expect("JSON")
}

/// Run with `--view` into the scratch directory; returns the JSON and the HTML path.
fn view(dir: &Dir, board: &str, text: &str) -> (Value, PathBuf) {
    let mut o = opts(dir, board, text);
    let html = dir.path().join("view.html");
    o.view = Some(html.clone());
    (json(&o), html)
}

/// Data object of the viewer HTML.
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

/// A headless browser, or a panic that says how to give one (C1 needs it; no skip).
fn browser() -> PathBuf {
    if let Some(p) = std::env::var_os("LOHUWIKA_TEST_BROWSER") {
        return PathBuf::from(p);
    }
    let mut found = Vec::new();
    for name in [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
    ] {
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                found.push(dir.join(name));
            }
        }
    }
    for p in [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    ] {
        found.push(PathBuf::from(p));
    }
    found.into_iter().find(|p| p.is_file()).unwrap_or_else(|| {
        panic!(
            "no headless browser: install Chromium, Chrome or Edge, or set LOHUWIKA_TEST_BROWSER"
        )
    })
}

fn file_url(p: &Path) -> String {
    let s = p
        .canonicalize()
        .expect("path")
        .to_string_lossy()
        .replace('\\', "/");
    let s = s.trim_start_matches("//?/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

/// Open `html` with `#test=<cmds>` and return the JSON of `#test-out`.
fn clicks(dir: &Dir, html: &Path, cmds: &str) -> Value {
    let profile = dir.path().join("browser-profile");
    let mut child = Command::new(browser())
        .args([
            "--headless",
            "--disable-gpu",
            "--no-sandbox",
            "--no-first-run",
            "--disable-extensions",
            &format!("--user-data-dir={}", profile.display()),
            "--dump-dom",
            &format!("{}#test={cmds}", file_url(html)),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start browser");
    // Read while the browser runs: the DOM is larger than a pipe buffer.
    let mut stdout = child.stdout.take().expect("stdout");
    let reader = std::thread::spawn(move || {
        let mut dom = String::new();
        std::io::Read::read_to_string(&mut stdout, &mut dom).map(|_| dom)
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().expect("browser state") {
            break s;
        }
        if start.elapsed() > Duration::from_secs(120) {
            let _ = child.kill();
            panic!("browser did not finish in 120 s");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let dom = reader.join().expect("reader").expect("DOM");
    assert!(status.success(), "browser failed: {status}");
    let a = dom.find(r#"<pre id="test-out">"#).expect("test-out in DOM") + 19;
    let b = a + dom[a..].find("</pre>").expect("end of test-out");
    let text = dom[a..b]
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("test-out JSON: {e}: {text}"))
}

fn ends(click: &Value) -> Vec<String> {
    click["lines"]
        .as_array()
        .expect("lines")
        .iter()
        .map(|l| l["end"].as_str().unwrap_or("none").to_owned())
        .collect()
}

fn count(v: &[String], name: &str) -> usize {
    v.iter().filter(|x| *x == name).count()
}

#[test]
fn c1_view_is_self_contained_and_loads() {
    let dir = Dir::new("field-c1");
    let (_, html) = view(&dir, "strip.kicad_pcb", STRIP);
    let text = std::fs::read_to_string(&html).expect("html");
    assert!(text.contains(
        "content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:\""
    ));
    for bad in [
        "http://",
        "https://",
        " src=",
        "<link",
        "@import",
        "fetch(",
        "XMLHttpRequest",
    ] {
        assert!(!text.contains(bad), "view contains {bad}");
    }
    let out = clicks(&dir, &html, "");
    assert_eq!(out["layers"], serde_json::json!(["F.Cu", "B.Cu"]));
}

#[test]
fn c2_strip_arrows_point_from_source_to_sink() {
    let dir = Dir::new("field-c2");
    let (_, html) = view(&dir, "strip.kicad_pcb", STRIP);
    let d = data(&std::fs::read_to_string(&html).expect("html"));
    let (jx, jy, grp) = (f32s(&d["jx"]), f32s(&d["jy"]), i32s(&d["group"]));
    let nx = d["nx"].as_u64().expect("nx") as usize;
    let h = d["h"].as_f64().expect("h");
    let ox = d["origin"][0].as_f64().expect("origin");
    let mut arrows = 0;
    for c in 0..jx.len() {
        let j = jx[c].hypot(jy[c]);
        if grp[c] >= 0 || jx[c].is_nan() || j == 0.0 {
            continue;
        }
        arrows += 1;
        assert!(
            jx[c] > 0.0 && jy[c].abs() < 1e-3 * j,
            "cell {c}: {} {}",
            jx[c],
            jy[c]
        );
    }
    assert!(arrows > 1000, "{arrows}");
    // Middle of the strip: x = 30 mm, row of y = 5 mm on F.Cu.
    let ix = ((30.0 - ox) / h) as usize;
    let iy = ((5.0 - d["origin"][1].as_f64().expect("origin")) / h) as usize;
    let c = iy * nx + ix;
    let want = 1.0 / (5.0 * 0.035);
    assert!(((jx[c] - want) / want).abs() < 0.01, "{}", jx[c]);
}

#[test]
fn c4_click_in_the_strip_middle() {
    let dir = Dir::new("field-c4");
    let (_, html) = view(&dir, "strip.kicad_pcb", STRIP);
    let out = clicks(&dir, &html, "click:F.Cu:30.1:5.1");
    let p = &out["clicks"][0];
    assert_eq!(p["net"], "S");
    let j = p["j_a_mm2"].as_f64().expect("J");
    assert!((j - 5.714).abs() < 0.0572, "{j}");
    let dir_deg = p["dir_deg"].as_f64().expect("direction");
    assert!(dir_deg <= 1.0 || dir_deg >= 359.0, "{dir_deg}");
    // Half way: 2.4 of 4.794 mV above the sink (the reference).
    let v = p["v_mv"].as_f64().expect("V");
    assert!((v - 4.794 / 2.0).abs() < 0.05, "{v}");
    assert_eq!(p["track_width_mm"].as_f64(), Some(5.0));
    let tip = p["tooltip"].as_str().expect("tooltip");
    assert!(tip.contains("|J| ") && tip.contains("direction "), "{tip}");
    // Off the copper.
    let out = clicks(&dir, &html, "click:B.Cu:30:5");
    assert_eq!(out["clicks"][0]["copper"], false);
}

#[test]
fn c5_input_pad_of_fan_asym_feeds_all_branches() {
    let dir = Dir::new("field-c5");
    let (_, html) = view(&dir, "fan_asym.kicad_pcb", FAN);
    let out = clicks(&dir, &html, "click:F.Cu:20:10");
    let p = &out["clicks"][0];
    assert_eq!(p["group"]["name"], "J1.1");
    assert!((p["group"]["current_a"].as_f64().expect("I") - 10.0).abs() < 1e-3);
    assert!(p["tooltip"]
        .as_str()
        .expect("tooltip")
        .contains("J1.1: 10.0000 A into the copper"));
    let e = ends(p);
    assert_eq!(e.len(), 64);
    let n: Vec<usize> = ["J2.1", "J3.1", "J4.1", "J5.1"]
        .iter()
        .map(|x| count(&e, x))
        .collect();
    assert!(n.iter().all(|k| *k > 0), "{n:?}");
    assert!(n[0] > n[1] && n[0] > n[2] && n[0] > n[3], "{n:?}");
    assert_eq!(n.iter().sum::<usize>(), 64, "{e:?}");
}

#[test]
fn c6_ground_pad_without_plane_shows_the_track_path_over_both_layers() {
    let dir = Dir::new("field-c6");
    let (v, html) = view(&dir, "tracks_only.kicad_pcb", TRACKS);
    let out = clicks(
        &dir,
        &html,
        "click:F.Cu:45:15;click:F.Cu:45:5;click:B.Cu:32:15",
    );
    let j3 = &out["clicks"][0];
    let i3 = j3["group"]["current_a"].as_f64().expect("I");
    assert!(i3 < -0.1, "{i3}");
    assert!(j3["tooltip"]
        .as_str()
        .expect("tip")
        .contains("A out of the copper"));
    for l in j3["lines"].as_array().expect("lines") {
        assert_eq!(l["end"], "J1.1");
        assert_eq!(l["layers"], serde_json::json!(["F.Cu", "B.Cu", "F.Cu"]));
    }
    let j2 = &out["clicks"][1];
    assert!(ends(j2).iter().all(|e| e == "J1.1"));
    let i2 = j2["group"]["current_a"].as_f64().expect("I");
    assert!((i2 + i3 + 2.0).abs() < 1e-3, "{i2} {i3}");
    // On the B.Cu track: current towards +x, track width 1 mm.
    let t = &out["clicks"][2];
    assert_eq!(t["track_width_mm"].as_f64(), Some(1.0));
    assert!(t["dir_deg"].as_f64().expect("dir") < 1.0);
    // JSON pads list the same currents.
    let pads = v["results"]["pads"].as_array().expect("pads");
    assert_eq!(pads[0]["name"], "J1.1");
    assert_eq!(pads[0]["current_a"].as_f64(), Some(2.0));
}

fn necks(v: &Value) -> Vec<(f64, f64, f64, f64)> {
    v["results"]["hotspots"]["necks"]
        .as_array()
        .expect("necks")
        .iter()
        .map(|n| {
            (
                n["x_mm"].as_f64().expect("x"),
                n["y_mm"].as_f64().expect("y"),
                n["density_a_mm2"].as_f64().expect("J"),
                n["net_median_a_mm2"].as_f64().expect("median"),
            )
        })
        .collect()
}

fn near(n: &(f64, f64, f64, f64), x: f64, y: f64) -> bool {
    (n.0 - x).hypot(n.1 - y) < 1.5
}

#[test]
fn c7_slot_ends_are_necks() {
    let dir = Dir::new("field-c7");
    let v = json(&opts(&dir, "plane_slot.kicad_pcb", PLANE));
    let n = necks(&v);
    for (x, y) in [(30.0, 3.0), (30.0, 27.0)] {
        let hit = n
            .iter()
            .find(|k| near(k, x, y))
            .unwrap_or_else(|| panic!("{x} {y}: {n:?}"));
        assert!(hit.2 > 5.0 * hit.3, "{hit:?}");
    }
    assert_eq!(v["results"]["hotspots"]["necks_total"], 2);
}

#[test]
fn c8_plane_without_slot_has_no_neck_there() {
    let dir = Dir::new("field-c8");
    let v = json(&opts(&dir, "plane_plain.kicad_pcb", PLANE));
    let n = necks(&v);
    assert!(
        !n.iter().any(|k| near(k, 30.0, 3.0) || near(k, 30.0, 27.0)),
        "{n:?}"
    );
    // A lower factor finds the pad edges, still not the middle.
    let v = json(&opts(
        &dir,
        "plane_plain.kicad_pcb",
        &format!("[field]\nneck_factor = 2\n\n{PLANE}"),
    ));
    let n = necks(&v);
    assert!(!n.is_empty());
    assert!(!n.iter().any(|k| near(k, 30.0, 3.0) || near(k, 30.0, 27.0)));
}

#[test]
fn c9_same_input_gives_identical_html_and_json() {
    let dir = Dir::new("field-c9");
    let mut o = opts(&dir, "fan_asym.kicad_pcb", FAN);
    let a_html = dir.path().join("a.html");
    let b_html = dir.path().join("b.html");
    o.view = Some(a_html.clone());
    let a = run(&o).expect("run").stdout;
    o.view = Some(b_html.clone());
    let b = run(&o).expect("run").stdout;
    assert_eq!(a, b);
    assert_eq!(
        std::fs::read(&a_html).expect("a"),
        std::fs::read(&b_html).expect("b")
    );
}

#[test]
fn c10_unknown_reference_net_is_e0940() {
    let dir = Dir::new("field-c10");
    let mut o = opts(&dir, "strip.kicad_pcb", STRIP);
    o.ref_net = Some("NOPE".to_owned());
    let html = dir.path().join("x.html");
    o.view = Some(html.clone());
    let e = error(&o);
    assert_eq!(e.to_string(), "error E0940: reference net 'NOPE' not found");
    assert_eq!(e.exit, 1);
    assert!(!html.exists());
    // Same through the config.
    let e = error(&opts(
        &dir,
        "strip.kicad_pcb",
        &format!("[field]\nref_net = \"NOPE\"\n\n{STRIP}"),
    ));
    assert_eq!(e.code, "E0940");
}

#[test]
fn reference_net_sets_zero_and_unsolved_net_is_e0941() {
    let dir = Dir::new("field-ref");
    let v = json(&opts(&dir, "strip.kicad_pcb", STRIP));
    assert_eq!(v["results"]["reference"]["from"], "sink out");
    assert_eq!(v["results"]["reference"]["voltage_mv"].as_f64(), Some(0.0));
    let mut o = opts(&dir, "strip.kicad_pcb", STRIP);
    o.ref_net = Some("S".to_owned());
    let v = json(&o);
    assert_eq!(v["results"]["reference"]["from"], "net S");
    // two_layer_small: current through the GND zone on B.Cu; VCC is not connected to a
    // sink.
    let text = "[[dc_source]]\nname = \"in\"\nlayer = \"B.Cu\"\nfrom = [2, 2]\nto = [3, 3]\n\
                current = 0.1\n\n[[dc_sink]]\nname = \"out\"\nlayer = \"B.Cu\"\n\
                from = [36, 26]\nto = [38, 28]\n";
    let mut o = opts(&dir, "two_layer_small.kicad_pcb", text);
    o.ref_net = Some("GND".to_owned());
    assert_eq!(json(&o)["results"]["reference"]["from"], "net GND");
    o.ref_net = Some("VCC".to_owned());
    assert_eq!(
        error(&o).to_string(),
        "error E0941: reference net 'VCC' carries no current (no path to a sink)"
    );
}

#[test]
fn dc_errors_pass_through_and_no_view_is_written() {
    let dir = Dir::new("field-dc-error");
    let mut o = opts(
        &dir,
        "strip.kicad_pcb",
        "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n",
    );
    let html = dir.path().join("v.html");
    o.view = Some(html.clone());
    assert_eq!(
        error(&o).to_string(),
        "error E0900: no path from source 'in' to any sink"
    );
    assert!(!html.exists());
}

#[test]
fn layer_without_current_is_named() {
    let dir = Dir::new("field-layers");
    let v = json(&opts(&dir, "strip.kicad_pcb", STRIP));
    assert_eq!(
        v["results"]["layers"],
        serde_json::json!([{"current": true, "name": "F.Cu"}, {"current": false, "name": "B.Cu"}])
    );
    assert_eq!(v["warnings"], serde_json::json!(["no current on B.Cu"]));
    let v = json(&opts(&dir, "tracks_only.kicad_pcb", TRACKS));
    assert_eq!(v["warnings"], serde_json::json!([]));
}

#[test]
fn via_limit_lists_overloaded_vias() {
    let dir = Dir::new("field-vias");
    // Each via of the J3 detour carries the J3 current (about 0.9 A).
    let v = json(&opts(&dir, "tracks_only.kicad_pcb", TRACKS));
    assert_eq!(v["results"]["hotspots"]["vias"], serde_json::json!([]));
    let v = json(&opts(
        &dir,
        "tracks_only.kicad_pcb",
        &format!("[field]\nvia_limit_a = 0.5\n\n{TRACKS}"),
    ));
    let vias = v["results"]["hotspots"]["vias"].as_array().expect("vias");
    assert_eq!(vias.len(), 2);
    let j3 = -v["results"]["pads"][2]["current_a"].as_f64().expect("J3");
    for via in vias {
        assert_eq!(via["limit_a"].as_f64(), Some(0.5));
        assert!(
            (via["current_a"].as_f64().expect("I") - j3).abs() < 1e-3,
            "{via}"
        );
        assert_eq!(via["net"], "GND");
    }
}

#[test]
fn top_density_spots_are_apart() {
    let dir = Dir::new("field-top");
    let v = json(&opts(&dir, "fan_asym.kicad_pcb", FAN));
    let top = v["results"]["hotspots"]["density"].as_array().expect("top");
    assert_eq!(top.len(), 10);
    let p: Vec<(f64, f64, f64)> = top
        .iter()
        .map(|t| {
            (
                t["x_mm"].as_f64().expect("x"),
                t["y_mm"].as_f64().expect("y"),
                t["density_a_mm2"].as_f64().expect("J"),
            )
        })
        .collect();
    for (i, a) in p.iter().enumerate() {
        for b in &p[i + 1..] {
            assert!((a.0 - b.0).hypot(a.1 - b.1) >= 1.0, "{a:?} {b:?}");
            assert!(a.2 >= b.2);
        }
    }
    assert_eq!(
        p[0].2,
        v["results"]["max_current_density_a_mm2"]
            .as_f64()
            .expect("max")
    );
}

#[test]
fn png_dir_holds_one_image_per_layer() {
    let dir = Dir::new("field-png");
    let mut o = opts(&dir, "strip.kicad_pcb", STRIP);
    let out = dir.path().join("png");
    // TC-046-2: option `png_dir` (`--png-dir`) instead of `png` (Henry, 2026-12-09).
    o.png_dir = Some(out.clone());
    json(&o);
    for l in ["F.Cu", "B.Cu"] {
        let img = std::fs::read(out.join(format!("{l}.png"))).expect("png");
        assert_eq!(&img[1..4], b"PNG");
        // 240 x 40 cells at 6 px per cell (1600 / 240).
        assert_eq!(&img[16..24], &[0, 0, 5, 160, 0, 0, 0, 240]);
    }
}

#[test]
fn write_errors_are_e0942_and_options_belong_to_their_tool() {
    let dir = Dir::new("field-write");
    let mut o = opts(&dir, "strip.kicad_pcb", STRIP);
    o.view = Some(dir.path().join("missing").join("v.html"));
    assert_eq!(error(&o).code, "E0942");
    let mut o = opts(&dir, "strip.kicad_pcb", STRIP);
    o.tool = "dc".to_owned();
    o.view = Some(dir.path().join("v.html"));
    let e = error(&o);
    assert_eq!(
        e.to_string(),
        "error E0706: --view and --ref-net are options of the tool field, not 'dc'"
    );
    assert_eq!(e.exit, 2);
    let mut o = opts(&dir, "strip.kicad_pcb", STRIP);
    o.loss_out = Some(dir.path().join("l"));
    assert_eq!(
        error(&o).to_string(),
        "error E0706: --loss-out is an option of the tool dc, not 'field'"
    );
    // --png is a file in every tool; field takes --png-dir.
    let mut o = opts(&dir, "strip.kicad_pcb", STRIP);
    o.png = Some(dir.path().join("p.png"));
    let e = error(&o);
    assert_eq!(
        e.to_string(),
        "error E0706: --png is an option of the tool dc; field writes one image per layer with --png-dir <dir>"
    );
    assert_eq!(e.exit, 2);
    let mut o = opts(&dir, "strip.kicad_pcb", STRIP);
    o.tool = "dc".to_owned();
    o.png_dir = Some(dir.path().join("d"));
    assert_eq!(
        error(&o).to_string(),
        "error E0706: --png-dir is an option of the tool field, not 'dc'"
    );
}

#[test]
fn field_config_errors() {
    let dir = Dir::new("field-cfg");
    for (text, msg) in [
        (
            "[field]\nneck_factor = 1\n",
            "neck_factor must be a number > 1",
        ),
        (
            "[field]\nvia_limit_a = 0\n",
            "via_limit_a must be a number > 0",
        ),
        ("[field]\nref_net = 3\n", "ref_net must be a net name"),
    ] {
        let e = error(&opts(&dir, "strip.kicad_pcb", &format!("{text}\n{STRIP}")));
        assert_eq!(e.code, "E0705");
        assert!(e.message.ends_with(msg), "{e}");
    }
    let e = error(&opts(
        &dir,
        "strip.kicad_pcb",
        &format!("[field]\ncolour = 1\n\n{STRIP}"),
    ));
    assert_eq!(e.code, "E0702");
}

#[test]
fn png_dir_that_cannot_be_created_is_e0942() {
    // Cleanup 084: E0942 for `--png-dir` had no test. A file blocks the directory.
    let dir = Dir::new("field-png-e0942");
    let blocker = dir.write("blocked", "file");
    let mut o = opts(&dir, "strip.kicad_pcb", STRIP);
    o.png_dir = Some(blocker.join("png"));
    let e = error(&o);
    assert_eq!(e.code, "E0942");
    assert!(
        e.to_string().starts_with("error E0942: cannot write '"),
        "{e}"
    );
}

#[test]
fn ref_net_option_wins_over_the_config() {
    // Cleanup 084: `--ref-net` and `[field] ref_net` together; the option wins.
    let dir = Dir::new("field-ref-both");
    let mut o = opts(
        &dir,
        "strip.kicad_pcb",
        &format!("[field]\nref_net = \"NOPE\"\n\n{STRIP}"),
    );
    o.ref_net = Some("S".to_owned());
    assert_eq!(json(&o)["results"]["reference"]["from"], "net S");
}

/// `(name, current_a)` of `results.<key>`.
fn currents(v: &Value, key: &str) -> Vec<(String, f64)> {
    let list = v["results"][key].as_array().expect("list");
    list.iter()
        .map(|e| {
            let name = e["name"].as_str().expect("name").to_owned();
            (name, e["current_a"].as_f64().expect("current_a"))
        })
        .collect()
}

/// Layer names of the zone outlines in the viewer data, `plane_plain` with the zone on
/// `layers` (as in the board file).
fn zone_layers(tag: &str, layers: &str) -> Vec<String> {
    let dir = Dir::new(tag);
    let mut o = opts(&dir, "plane_plain.kicad_pcb", PLANE);
    let board = dir.path().join("plane_plain.kicad_pcb");
    let text = std::fs::read_to_string(&board).expect("board");
    let at = text.find("(zone").expect("zone");
    let (head, zone) = text.split_at(at);
    let zone = zone.replacen("(layer \"F.Cu\")", layers, 1);
    std::fs::write(&board, format!("{head}{zone}")).expect("write board");
    let html = dir.path().join("view.html");
    o.view = Some(html.clone());
    json(&o);
    let d = data(&std::fs::read_to_string(&html).expect("html"));
    let names: Vec<&str> = d["layers"]
        .as_array()
        .expect("layers")
        .iter()
        .map(|l| l.as_str().expect("layer name"))
        .collect();
    let zones = d["zones"].as_array().expect("zones");
    for z in zones {
        assert_eq!(
            z["points"], zones[0]["points"],
            "same outline on every layer"
        );
    }
    zones
        .iter()
        .map(|z| names[z["layer"].as_u64().expect("layer") as usize].to_owned())
        .collect()
}

// LoHuWiKa#091 C1, C2: the outline is on every copper layer of the zone, only there.
#[test]
fn t091_c1_c2_zone_outline_on_every_layer() {
    let both = ["F.Cu", "B.Cu"];
    assert_eq!(zone_layers("f091-fb", "(layers \"F&B.Cu\")"), both);
    assert_eq!(zone_layers("f091-all", "(layers \"*.Cu\")"), both);
    assert_eq!(zone_layers("f091-two", "(layers \"F.Cu\" \"B.Cu\")"), both);
    assert_eq!(zone_layers("f091-one", "(layer \"F.Cu\")"), ["F.Cu"]);
    // A layer the board does not have: no outline, no error.
    assert_eq!(
        zone_layers("f091-none", "(layers \"F.Cu\" \"In1.Cu\")"),
        ["F.Cu"]
    );
}

// LoHuWiKa#091 C3, C4: areas of sources and sinks are in `areas`, pads in `pads`.
#[test]
fn t091_c3_c4_areas_have_their_own_list() {
    let dir = Dir::new("f091-areas");
    let areas = "[[dc_source]]\nname = \"in\"\nlayer = \"B.Cu\"\nfrom = [2, 2]\nto = [3, 28]\ncurrent = 1.0\n\n\
        [[dc_sink]]\nname = \"out\"\nlayer = \"B.Cu\"\nfrom = [37, 2]\nto = [38, 28]\n";
    let v = json(&opts(&dir, "two_layer_small.kicad_pcb", areas));
    let got = currents(&v, "areas");
    assert_eq!(got.len(), 2, "{got:?}");
    for (name, current) in [("in", 1.0), ("out", -1.0)] {
        let (_, i) = got.iter().find(|g| g.0 == name).expect(name);
        assert!((i - current).abs() < 1e-6, "{got:?}");
    }
    let pads = currents(&v, "pads");
    assert!(pads.iter().all(|p| p.0.contains('.')), "{pads:?}");

    // Pad source, area sink; then pads only.
    let mixed = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
        [[dc_sink]]\nname = \"out\"\nlayer = \"F.Cu\"\nfrom = [54, 0]\nto = [55, 10]\n";
    let v = json(&opts(&dir, "strip.kicad_pcb", mixed));
    let (pads, areas) = (currents(&v, "pads"), currents(&v, "areas"));
    assert_eq!((pads.len(), pads[0].0.as_str()), (1, "J1.1"), "{pads:?}");
    assert_eq!((areas.len(), areas[0].0.as_str()), (1, "out"), "{areas:?}");
    let v = json(&opts(&dir, "strip.kicad_pcb", STRIP));
    assert_eq!(v["results"]["areas"], serde_json::json!([]));
    assert_eq!(currents(&v, "pads").len(), 2);
}

/// LoHuWiKa#047: `return_detour`, 1 A from J1 along the track, back through R1 and the plane.
const DETOUR: &str = "[dc]\ngrid_mm = 0.5\n\n[hf]\npeec_grid_mm = 1.0\n\n\
    [[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
    [[dc_sink]]\nname = \"out\"\npad = \"J3.1\"\n\n\
    [[dc_element]]\nname = \"R1\"\npads = [\"J2.1\", \"J4.1\"]\nresistance = 1.0\n";

#[test]
fn t047_viewer_switches_frequency_dc_and_near_field() {
    // LoHuWiKa#047 R1 to R3 in the browser: the page lists DC and the frequency, the 10 MHz view
    // has its return on B.Cu under the track (y = 3.5), the DC toggle the short way (y = 12.5),
    // and the values match the data of the file.
    let dir = Dir::new("field-t047");
    let mut o = opts(&dir, "return_detour.kicad_pcb", DETOUR);
    let html = dir.path().join("view.html");
    o.view = Some(html.clone());
    o.freq = Some("1e7".to_owned());
    let doc = json(&o);
    let out = clicks(
        &dir,
        &html,
        "view:10%20MHz;probe:B.Cu:11:3.5;probe:B.Cu:11:12.5;dc:on;probe:B.Cu:11:3.5;\
         probe:B.Cu:11:12.5;dc:off;near:on;probe:F.Cu:11:3.5;view:potential;probe:B.Cu:11:3.5",
    );
    let hf = &out["hf"];
    assert_eq!(hf["views"], serde_json::json!(["DC", "10 MHz"]));
    let p = hf["probes"].as_array().expect("probes");
    let j = |k: usize| p[k]["j_a_mm2"].as_f64().expect("j");
    assert_eq!(
        (&p[0]["view"], &p[2]["view"]),
        (&Value::from("10 MHz"), &Value::from("DC"))
    );
    assert!(
        j(0) > j(1),
        "10 MHz: {} under, {} on the short way",
        j(0),
        j(1)
    );
    assert!(j(2) < j(3), "DC: {} under, {} on the short way", j(2), j(3));
    // |H| of the page equals the largest value of the JSON at its place.
    let f = &doc["results"]["hf"]["frequencies"][0];
    let at = (
        f["max_h_at"]["x_mm"].as_f64().expect("number"),
        f["max_h_at"]["y_mm"].as_f64().expect("number"),
    );
    let h = p[4]["h_a_m"].as_f64().expect("h");
    assert!(
        h > 0.0 && h <= f["max_h_a_m"].as_f64().expect("number") + 1e-3,
        "{h} at {at:?}"
    );
    assert_eq!(p[5]["view"], "potential");
    // The legend names what is drawn: phase, |H|, potential.
    assert_eq!(p[0]["legend"], serde_json::json!(["phase -90°", "90°"]));
    assert_eq!(p[2]["legend"], p[0]["legend"]);
    let top = |k: usize| p[k]["legend"][1].as_str().expect("legend").to_owned();
    assert_eq!(p[4]["legend"][0], "0 A/m");
    assert!(top(4).ends_with(" A/m"), "{}", top(4));
    assert!(top(5).ends_with(" mV"), "{}", top(5));
}
