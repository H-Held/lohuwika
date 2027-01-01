// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#037: temperature of the board over time (eval C1 to C18 and edge cases).
//!
//! Every reference is a formula of its own here: fin, heat conduction into a wall, cooling of a body
//! by convection and by radiation, energy from the config. None comes from the solver.

mod common;

use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};

use common::{changed, error, fixture, Dir};
use lohuwika_layout::board::{self, Board};
use lohuwika_layout::config::{self, Config};
use lohuwika_layout::sexpr::{self, Sx};
use lohuwika_layout::thermal::model::Balance;
use lohuwika_layout::thermal::{State, Thermal};
use lohuwika_layout::{run, LayoutError, Options};
use lohuwika_math::{atan, cosh, exp, ln, powi, sin, sinh};
use serde_json::Value;

const FIN: &str = "[thermal]\nemissivity = 0\nk_fr4_in_plane = 0\n\n\
                   [[heat_source]]\nref = \"R1\"\npower_w = 1.0\n";

const STRIP: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n\
                     [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";

const FAN: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 10.0\n\n\
    [[dc_sink]]\nname = \"out1\"\npad = \"J2.1\"\n\n\
    [[dc_sink]]\nname = \"out2\"\npad = \"J3.1\"\n\n\
    [[dc_sink]]\nname = \"out3\"\npad = \"J4.1\"\n\n\
    [[dc_sink]]\nname = \"out4\"\npad = \"J5.1\"\n";

/// A board without copper, `w` x `h` mm.
fn bare(w: f64, h: f64) -> String {
    format!(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n\
         (gr_rect (start 0 0) (end {w} {h}) (stroke (width 0.05) (type solid)) (fill no) \
         (layer \"Edge.Cuts\")))\n"
    )
}

/// A board and its config, read as the tool reads them.
struct Case {
    board: Board,
    root: Sx,
    cfg: Config,
}

impl Case {
    fn new(dir: &Dir, board_file: &Path, config: &str) -> Self {
        let (board, bytes) = board::read(board_file).expect("board");
        let path = dir.write("lohuwika-layout.toml", config);
        let cfg = config::load(Some(&path), board_file).expect("config");
        cfg.check_names(&board).expect("names");
        let root = sexpr::parse(&String::from_utf8_lossy(&bytes)).expect("board text");
        Case { board, root, cfg }
    }

    fn thermal(&self) -> Thermal<'_> {
        Thermal::new(&self.board, &self.root, &self.cfg).expect("thermal model")
    }
}

/// The steady state.
fn steady(t: &Thermal<'_>) -> State {
    t.run(None, true, &mut |_| Ok(())).expect("steady state").0
}

/// The states of a run to `t_end`, without the one at t = 0.
fn states(t: &Thermal<'_>, t_end: f64) -> Vec<State> {
    let mut all = Vec::new();
    t.run(Some(t_end), false, &mut |s| {
        all.push(s.clone());
        Ok(())
    })
    .expect("run");
    all.remove(0);
    all
}

// ---- C1, C2, C10: the fin.

/// Rise over ambient of a strip of copper (length `l`, sheet `k·t`) that gives `h_eff` to the air and
/// gets `p` watts spread over its first `d` metres; both ends are closed. Solution of
/// `kt·θ'' = h_eff·θ − p/(w·d)`.
fn fin(x: f64) -> f64 {
    let (l, w, d, p) = (0.1, 0.01, 0.001, 1.0);
    let (k, t_copper, t_board, k_through, h) = (390.0, 70e-6, 1.6e-3, 0.3, 10.0);
    // The front gives heat directly, the back through the board.
    let h_eff = h + 1.0 / (1.0 / h + t_board / k_through);
    let m = f64::sqrt(h_eff / (k * t_copper));
    let high = p / (w * d) / h_eff;
    if x < d {
        high * (1.0 - sinh(m * (l - d)) / sinh(m * l) * cosh(m * x))
    } else {
        high * sinh(m * d) / sinh(m * l) * cosh(m * (l - x))
    }
}

/// Largest deviation of the front copper from [`fin`], relative.
fn fin_error(t: &Thermal<'_>) -> f64 {
    let s = steady(t);
    let g = t.grid();
    let cell = |ix: usize| {
        let rise = s.temperature[g.index(0, ix, g.ny / 2)] - 25.0;
        let want = fin(g.centre(ix, 0).0 * 1e-3);
        ((rise - want) / want).abs()
    };
    (0..g.nx).map(cell).fold(0.0, f64::max)
}

/// The limit of eval C1.
const FIN_LIMIT: f64 = 0.02;

#[test]
fn c1_fin_matches_the_formula() {
    // Hand values: h_eff 19.49 W/(m²·K), m 26.7 1/m, about 138 K at the source.
    assert!((fin(0.0) - 138.0).abs() < 2.0, "{}", fin(0.0));
    let dir = Dir::new("th-c1");
    let case = Case::new(&dir, &fixture("fin.kicad_pcb"), FIN);
    let e = fin_error(&case.thermal());
    assert!(e < FIN_LIMIT, "{e}");
}

#[test]
fn fin_converges_with_the_grid() {
    let dir = Dir::new("th-grid");
    let e = [1.0, 0.5].map(|h| {
        let text = format!("[dc]\ngrid_mm = {h:?}\n\n{FIN}");
        fin_error(&Case::new(&dir, &fixture("fin.kicad_pcb"), &text).thermal())
    });
    // Second order: half the cell, a quarter of the error.
    assert!(e[0] < 5e-3 && (3.5..4.5).contains(&(e[0] / e[1])), "{e:?}");
}

#[test]
fn c2_without_convection_on_one_side_the_fin_check_fails() {
    let dir = Dir::new("th-c2");
    let case = Case::new(&dir, &fixture("fin.kicad_pcb"), FIN);
    let mut thermal = case.thermal();
    thermal.model.h[1] = 0.0;
    let e = fin_error(&thermal);
    assert!(e > 10.0 * FIN_LIMIT, "{e}");
}

#[test]
fn c10_with_half_the_copper_conductivity_the_fin_check_fails() {
    let dir = Dir::new("th-c10");
    let text = FIN.replace("[thermal]\n", "[thermal]\nk_copper = 195\n");
    let case = Case::new(&dir, &fixture("fin.kicad_pcb"), &text);
    let e = fin_error(&case.thermal());
    assert!(e > 10.0 * FIN_LIMIT, "{e}");
}

// ---- Time: conduction into a wall, cooling of a body.

/// Temperature in a wall of thickness `l` that starts at 0 and gets 1 on one side at t = 0; the other
/// side is closed. `x` from the hot side, `a`: diffusivity.
fn wall(x: f64, t: f64, l: f64, a: f64) -> f64 {
    let term = |n: i32| {
        let k = f64::from(2 * n + 1) * PI / (2.0 * l);
        2.0 / (k * l) * sin(k * x) * exp(-k * k * a * t)
    };
    1.0 - (0..200).map(term).sum::<f64>()
}

/// Largest error against [`wall`] on bare FR4 at 20 s, in parts of the step.
fn wall_error(dir: &Dir, grid: f64, dt: f64) -> f64 {
    let board = dir.write("bare.kicad_pcb", &bare(10.0, 2.0));
    let hold = |layer: &str| {
        format!(
            "[[fixed_temperature]]\nname = \"{layer}\"\nlayer = \"{layer}\"\nfrom = [0, 0]\n\
             to = [{grid:?}, 2]\ntemperature_c = 125\n\n"
        )
    };
    let text = format!(
        "[dc]\ngrid_mm = {grid:?}\n\n[thermal]\nh = 0\nemissivity = 0\ndt = {dt:?}\n\n{}{}",
        hold("F.Cu"),
        hold("B.Cu")
    );
    let case = Case::new(dir, &board, &text);
    let thermal = case.thermal();
    let last = states(&thermal, 20.0).pop().expect("state");
    let g = thermal.grid();
    // The held cells end the wall at their centre.
    let at = |ix: usize| ix as f64 * grid * 1e-3;
    let l = (10.0 - grid / 2.0) * 1e-3;
    let e = (0..g.nx).map(|ix| {
        let t = (last.temperature[g.index(0, ix, 0)] - 25.0) / 100.0;
        (t - wall(at(ix), 20.0, l, 0.8 / 2.0e6)).abs()
    });
    e.fold(0.0, f64::max)
}

#[test]
fn heat_moves_into_the_board_as_the_formula_says() {
    let dir = Dir::new("th-wall");
    let e = [1.0, 0.5].map(|dt| wall_error(&dir, 0.125, dt));
    // Backward Euler: half the step, half the error.
    assert!(e[1] < 5e-3 && (1.8..2.2).contains(&(e[0] / e[1])), "{e:?}");
    let e = [1.0, 0.5].map(|grid| wall_error(&dir, grid, 0.01));
    assert!(e[1] < 4e-3 && (3.0..5.0).contains(&(e[0] / e[1])), "{e:?}");
}

/// Bare FR4 per side and m²: 0.8 mm of it.
const SIDE_J_PER_K_M2: f64 = 2.0e6 * 0.8e-3;

/// A bare board that starts at 125 °C in air of 25 °C: temperature after `t_end` seconds.
fn cooled(dir: &Dir, set: &str, dt: f64, t_end: f64) -> f64 {
    let board = dir.write("bare.kicad_pcb", &bare(3.0, 2.0));
    let text = format!("[dc]\ngrid_mm = 1.0\n\n[thermal]\nstart_c = 125\ndt = {dt:?}\n{set}");
    let case = Case::new(dir, &board, &text);
    let s = states(&case.thermal(), t_end).pop().expect("state");
    let (max, _) = s.hottest();
    let min = s.temperature.iter().copied().fold(f64::INFINITY, f64::min);
    assert!(max - min < 1e-9, "no gradient: {min} to {max}");
    max
}

#[test]
fn a_board_cools_by_convection_as_the_exponential() {
    let dir = Dir::new("th-cool");
    let want = 25.0 + 100.0 * exp(-10.0 / SIDE_J_PER_K_M2 * 100.0);
    let e = [2.0, 1.0].map(|dt| cooled(&dir, "emissivity = 0\n", dt, 100.0) - want);
    assert!(e[1] > 0.0 && e[1] < 0.2, "{e:?}");
    assert!((1.9..2.1).contains(&(e[0] / e[1])), "{e:?}");
}

#[test]
fn a_board_cools_by_radiation_with_the_fourth_power_in_kelvin() {
    let dir = Dir::new("th-rad");
    // Time in which a body cools from `from` to `to` kelvin: integral of dT / (T⁴ − Ta⁴).
    let a = 298.15;
    let primitive =
        |t: f64| ln((t - a) / (t + a)) / (4.0 * powi(a, 3)) - atan(t / a) / (2.0 * powi(a, 3));
    let rate = 0.9 * 5.670_374_419e-8 / SIDE_J_PER_K_M2;
    let time = |to: f64| (primitive(398.15) - primitive(to)) / rate;
    let e = [2.0, 1.0].map(|dt| time(cooled(&dir, "h = 0\n", dt, 200.0) + 273.15) / 200.0 - 1.0);
    // The numeric board is a little late, by half a step per time constant.
    assert!(
        e[1].abs() < 5e-3 && (1.9..2.1).contains(&(e[0] / e[1])),
        "{e:?}"
    );
    // The check sees a slope that is only right at ambient.
    let linear = 25.0 + 100.0 * exp(-4.0 * powi(a, 3) * rate * 200.0);
    assert!((time(linear + 273.15) / 200.0 - 1.0).abs() > 0.1);
}

// ---- Energy.

fn sum(states: &[State], f: impl Fn(&Balance) -> f64) -> f64 {
    states.iter().map(|s| f(&s.balance)).sum()
}

/// Limit of R6.
const ENERGY_LIMIT: f64 = 1e-6;

#[test]
fn c13_input_is_the_loss_of_the_copper_and_of_the_part() {
    let dir = Dir::new("th-c13");
    let text = format!(
        "[dc]\ngrid_mm = 0.5\n\n{}\n[[heat_source]]\nref = \"J2\"\npower_w = 1.0\n",
        STRIP.replace("current = 1.0", "current = 5.0")
    );
    let case = Case::new(&dir, &fixture("strip.kicad_pcb"), &text);
    let all = states(&case.thermal(), 10.0);
    let input = sum(&all, |b| b.electrical + b.parts);
    let joule: f64 = all.iter().map(|s| s.joule).sum();
    // 5 A through 4.8 mOhm that gets warmer: a little above 1.2 J.
    assert!(joule > 1.2 && joule < 1.4, "{joule}");
    assert!(
        (input / (joule + 10.0) - 1.0).abs() < ENERGY_LIMIT,
        "{input}"
    );
    assert!(all.iter().all(|s| s.balance.error() < ENERGY_LIMIT));
}

#[test]
fn the_balance_finds_a_wrong_temperature_and_wrong_heat() {
    let dir = Dir::new("th-balance");
    let text = format!("[dc]\ngrid_mm = 1.0\n\n{FAN}");
    let case = Case::new(&dir, &fixture("fan_asym.kicad_pcb"), &text);
    let thermal = case.thermal();
    let all = states(&thermal, 1.0);
    let (a, b) = (&all[4], &all[5]);
    let none = vec![0.0; b.temperature.len()];
    let again = |after: &[f64], electrical: f64| {
        let balance = thermal
            .model
            .balance(Some(&a.temperature), after, &none, 0.1);
        let electrical = electrical * b.balance.electrical;
        Balance {
            electrical,
            ..balance
        }
        .error()
    };
    assert!(again(&b.temperature, 1.0) < ENERGY_LIMIT);
    let mut wrong = b.temperature.clone();
    wrong[500] += 0.001;
    assert!(again(&wrong, 1.0) > ENERGY_LIMIT);
    assert!(again(&b.temperature, 1.00001) > ENERGY_LIMIT);
}

#[test]
fn heat_into_a_held_place_and_from_it() {
    // A bar of bare FR4, one end held at 25 °C, 0.01 W at the other: closed to the air.
    let dir = Dir::new("th-held");
    let hold =
        "[[fixed_temperature]]\nname = \"screw\"\nlayer = \"F.Cu\"\nfrom = [0, 0]\nto = [5, 10]\n";
    let text = format!(
        "[thermal]\nh = 0\nemissivity = 0\ndt = 1\n\n{hold}\n[[heat_source]]\nref = \"TP1\"\npower_w = 0.5\n"
    );
    let s = steady(&Case::new(&dir, &fixture("fin.kicad_pcb"), &text).thermal());
    assert!(
        (s.balance.fixed / 0.5 - 1.0).abs() < ENERGY_LIMIT,
        "{:?}",
        s.balance
    );
    // Hand value: 94.5 mm of copper 70 um and FR4 1.6 mm, 10 mm wide.
    let want = 25.0 + 0.5 * 94.5e-3 / (0.01 * (390.0 * 70e-6 + 0.8 * 1.6e-3));
    let (max, _) = s.hottest();
    assert!((max - want).abs() < 0.01 * (want - 25.0), "{max} {want}");
    // The held place heats the board: that is input, and the balance still fits.
    let text = format!("[thermal]\ndt = 1\n\n{hold}temperature_c = 80\n");
    let all = states(
        &Case::new(&dir, &fixture("fin.kicad_pcb"), &text).thermal(),
        20.0,
    );
    assert!(all.iter().all(|s| s.balance.error() < ENERGY_LIMIT));
    assert!(sum(&all, |b| b.fixed) < -1.0);
    assert!(all.iter().all(|s| s.hottest().0 <= 80.0 + 1e-9));
}

/// LoHuWiKa#373 R3: a place given as a pad holds its temperature, as the area of this pad does.
#[test]
fn t373_a_held_pad_keeps_its_temperature() {
    let dir = Dir::new("th-held-pad");
    let text = "[thermal]\ndt = 1\n\n[[heat_source]]\nref = \"R1\"\npower_w = 0.5\n\n\
                [[fixed_temperature]]\nname = \"screw\"\npad = \"TP1.1\"\ntemperature_c = 40\n";
    let (o, csv) = opts(&dir, "fin.kicad_pcb", text, 50.0);
    json(&o);
    let t = table(&csv);
    let held = t.column("T(TP1.1)");
    assert!(
        held.len() == 51 && held.iter().all(|v| *v == 40.0),
        "{held:?}"
    );
    // The rest of the board follows its heat and the air.
    let hot = t.column("T(R1)");
    assert!(hot[0] == 25.0 && hot[50] > 26.0, "{hot:?}");
    // Negative: without the entry the pad does not stay.
    let free = text.split("[[fixed").next().expect("text");
    let (o, csv) = opts(&dir, "fin.kicad_pcb", free, 50.0);
    json(&o);
    assert!(table(&csv).column("T(TP1.1)").iter().all(|v| *v < 39.0));
}

/// The pixels of an image of the tools: 8 bit RGB, packed without compression.
fn pixels(png: &[u8]) -> (usize, Vec<u8>) {
    let word = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().expect("4")) as usize;
    let width = word(16);
    let mut packed = Vec::new();
    let mut at = 8;
    while at < png.len() {
        let size = word(at);
        if &png[at + 4..at + 8] == b"IDAT" {
            packed.extend_from_slice(&png[at + 8..at + 8 + size]);
        }
        at += size + 12;
    }
    // Two bytes of head, then stored blocks: last, length, its complement.
    let (mut raw, mut at) = (Vec::new(), 2);
    loop {
        let size = usize::from(u16::from_le_bytes([packed[at + 1], packed[at + 2]]));
        raw.extend_from_slice(&packed[at + 5..at + 5 + size]);
        let last = packed[at] == 1;
        at += 5 + size;
        if last {
            break;
        }
    }
    // Each row starts with its filter: none.
    let rows = raw.chunks_exact(1 + 3 * width);
    assert!(rows.clone().all(|r| r[0] == 0) && rows.remainder().is_empty());
    (width, rows.flat_map(|r| r[1..].to_vec()).collect())
}

/// LoHuWiKa#373 R3: `png_range_c` sets the colours: a board at 50 degC everywhere.
#[test]
fn t373_the_range_sets_the_colours_of_the_images() {
    let dir = Dir::new("th-png-range");
    for (range, want) in [
        // A fifth of the way from blue (40, 90, 220) over white to red (255, 80, 50).
        ("[40, 90]", [126, 156, 234]),
        ("[60, 90]", [40, 90, 220]),
        ("[0, 40]", [255, 80, 50]),
    ] {
        let text = format!("[thermal]\nambient_c = 50\ndt = 1\npng_range_c = {range}\n");
        let (mut o, _) = opts(&dir, "fin.kicad_pcb", &text, 1.0);
        let images = dir.path().join("img");
        o.png_every = Some(1.0);
        o.png_dir = Some(images.clone());
        json(&o);
        for name in ["thermal_0000.png", "thermal_0001.png"] {
            let (width, rgb) = pixels(&fs::read(images.join(name)).expect("image"));
            assert_eq!(&rgb[..3], &want, "{range}");
            assert!(width > 100 && rgb.len() > 3 * width);
        }
    }
}

#[test]
fn c11_without_heat_the_board_has_the_temperature_of_the_air() {
    let dir = Dir::new("th-c11");
    let case = Case::new(
        &dir,
        &fixture("fan_asym.kicad_pcb"),
        "[thermal]\nambient_c = 60\n",
    );
    let s = steady(&case.thermal());
    assert!(s.temperature.iter().all(|t| (t - 60.0).abs() < 0.01));
    assert!(s.current.is_none());
    // From another start the end is the same.
    let text = "[thermal]\nambient_c = 60\nstart_c = 90\n";
    let s = steady(&Case::new(&dir, &fixture("fan_asym.kicad_pcb"), text).thermal());
    assert!(s.temperature.iter().all(|t| (t - 60.0).abs() < 0.01));
}

// ---- The whole tool with its files.

/// Options for a copy of `board`; the CSV is `out.csv` in `dir`.
fn opts(dir: &Dir, board: &str, config: &str, t_end: f64) -> (Options, PathBuf) {
    let b = dir.copy(board);
    dir.write("lohuwika-layout.toml", config);
    let mut o = Options::new("thermal", b);
    let csv = dir.path().join("out.csv");
    o.json = true;
    o.t_end = Some(t_end);
    o.csv = Some(csv.clone());
    (o, csv)
}

fn json(o: &Options) -> Value {
    serde_json::from_str(&run(o).expect("thermal run").stdout).expect("JSON")
}

struct Table {
    names: Vec<String>,
    rows: Vec<Vec<f64>>,
}

/// Reads a CSV; every line must be complete.
fn table(path: &Path) -> Table {
    let text = fs::read_to_string(path).expect("csv");
    assert!(text.ends_with('\n'), "half line at the end");
    let mut lines = text.lines();
    let names: Vec<String> = lines
        .next()
        .expect("header")
        .split(',')
        .map(str::to_owned)
        .collect();
    let layer = names.iter().position(|n| n == "max_layer");
    let rows = lines.map(|l| {
        let fields: Vec<&str> = l.split(',').collect();
        assert_eq!(fields.len(), names.len(), "{l}");
        let number = |(k, v): (usize, &&str)| -> f64 {
            if Some(k) == layer {
                return f64::NAN;
            }
            let v: f64 = v.parse().expect("number");
            // Only the time of the steady state is infinite.
            assert!(v.is_finite() || (k == 0 && v > 0.0), "{l}");
            v
        };
        fields.iter().enumerate().map(number).collect()
    });
    Table {
        rows: rows.collect(),
        names,
    }
}

impl Table {
    fn column(&self, name: &str) -> Vec<f64> {
        let k = self.names.iter().position(|n| n == name);
        let k = k.unwrap_or_else(|| panic!("no column {name} in {:?}", self.names));
        self.rows.iter().map(|r| r[k]).collect()
    }
}

fn files(dir: &Path, ending: &str) -> Vec<String> {
    let all = fs::read_dir(dir).expect("folder").flatten();
    let names = all.map(|e| e.file_name().to_string_lossy().into_owned());
    let mut names: Vec<String> = names.filter(|n| n.ends_with(ending)).collect();
    names.sort();
    names
}

#[test]
fn c5_without_tempco_the_currents_stay() {
    let dir = Dir::new("th-c5");
    let text = format!("[dc]\ngrid_mm = 1.0\n\n[thermal]\ntempco = 0\ndt = 10\n\n{FAN}");
    let (o, csv) = opts(&dir, "fan_asym.kicad_pcb", &text, 300.0);
    json(&o);
    let t = table(&csv);
    // 12 mW on 16 cm²: warmer by some 0.1 K.
    assert!(t.column("max_c").last().expect("row") > &25.1);
    for k in 1..=4 {
        let i = t.column(&format!("I(out{k})"));
        let (first, last) = (i[0], i[i.len() - 1]);
        assert!((last / first - 1.0).abs() < 1e-6, "{first} {last}");
    }
}

#[test]
fn c6_c15_c18_images_only_on_request_and_a_column_per_pad() {
    let dir = Dir::new("th-c6");
    let text = format!("[dc]\ngrid_mm = 1.0\n\n[thermal]\ndt = 5\n\n{FAN}");
    let (mut o, csv) = opts(&dir, "fan_asym.kicad_pcb", &text, 300.0);
    let v = json(&o);
    assert_eq!(files(dir.path(), ".png"), Vec::<String>::new());
    assert_eq!(files(dir.path(), ".html"), Vec::<String>::new());
    assert_eq!(
        files(dir.path(), ""),
        ["fan_asym.kicad_pcb", "lohuwika-layout.toml", "out.csv"]
    );
    assert_eq!(v["results"]["images"], Value::Array(Vec::new()));

    let images = dir.path().join("img");
    o.png_every = Some(60.0);
    o.png_dir = Some(images.clone());
    let v = json(&o);
    let names: Vec<String> = (0..6).map(|k| format!("thermal_{k:04}.png")).collect();
    assert_eq!(files(&images, ""), names);
    let list = v["results"]["images"].as_array().expect("images");
    let times: Vec<f64> = list.iter().filter_map(|i| i["t_s"].as_f64()).collect();
    assert_eq!(times, [0.0, 60.0, 120.0, 180.0, 240.0, 300.0]);
    let png = fs::read(images.join(&names[5])).expect("image");
    // 40 x 40 cells of 8 pixels, two layers and 4 rows between them.
    assert_eq!(&png[16..24], &[0, 0, 1, 64, 0, 0, 2, 132]);

    let t = table(&csv);
    assert_eq!(t.rows.len(), 61);
    for k in 1..=5 {
        let pad = t.column(&format!("T(J{k}.1)"));
        assert!(pad[0] == 25.0 && pad[60] > 25.0, "{pad:?}");
        assert_eq!(t.column(&format!("T(J{k})")).len(), 61);
    }
    // The JSON has the last row and the hottest pad first.
    let pads = v["results"]["pads"].as_array().expect("pads");
    let name = pads[0]["name"].as_str().expect("name");
    let last = t.column(&format!("T({name})"))[60];
    assert_eq!(pads[0]["temperature_c"].as_f64(), Some(last));
    assert_eq!(v["results"]["times"].as_array().map(Vec::len), Some(11));
}

/// Eval C16: the comparison of C7.
fn same_csv(a: &str, b: &str) -> bool {
    a == b
}

#[test]
fn c7_c16_same_input_gives_the_same_csv_and_a_clock_in_it_is_found() {
    let dir = Dir::new("th-c7");
    let text = format!("[dc]\ngrid_mm = 1.0\n\n[thermal]\ndt = 1\n\n{FAN}");
    let (o, csv) = opts(&dir, "fan_asym.kicad_pcb", &text, 60.0);
    let once = || {
        let v = json(&o);
        let clock = std::time::UNIX_EPOCH.elapsed().expect("clock").as_nanos();
        (v, fs::read_to_string(&csv).expect("csv"), clock)
    };
    let ((v1, a, t1), (v2, b, t2)) = (once(), once());
    assert_eq!(v1, v2);
    assert!(same_csv(&a, &b));
    // The same files with the time of day in every row, as a wrong program would write them.
    let with = |text: &str, clock: u128| -> String {
        text.lines().map(|l| format!("{l},{clock}\n")).collect()
    };
    assert!(!same_csv(&with(&a, t1), &with(&b, t2)));
}

#[test]
fn c8_too_much_current_stops_with_e0911_and_keeps_the_csv() {
    let dir = Dir::new("th-c8");
    let with = |amps: &str| {
        let strip = STRIP.replace("current = 1.0", &format!("current = {amps}"));
        format!("[dc]\ngrid_mm = 1.0\n\n{strip}")
    };
    let (o, csv) = opts(&dir, "strip.kicad_pcb", &with("500"), 10.0);
    let e = error(&o);
    assert_eq!((e.code, e.exit), ("E0911", 1));
    let text = e.to_string();
    let rest = text
        .strip_prefix("error E0911: temperature ")
        .expect("text");
    let (value, rest) = rest.split_once(" °C at (").expect("temperature");
    let (x, rest) = rest.split_once(", ").expect("x");
    let y = rest.strip_suffix(") mm; model not valid").expect("y");
    assert!(value.parse::<f64>().expect("number") > 1000.0, "{text}");
    let (x, y): (f64, f64) = (x.parse().expect("x"), y.parse().expect("y"));
    assert!(
        (5.0..55.0).contains(&x) && (2.5..7.5).contains(&y),
        "{text}"
    );
    // About 1.2 kW, 100 K per step: over after a few steps.
    let few = table(&csv);
    assert!((1..10).contains(&few.rows.len()), "{}", few.rows.len());
    assert!(few.column("max_c").iter().all(|t| *t <= 1000.0));

    // 70 A run away after some steps (60 A end at 915 °C, by radiation): all of them are in the file, none above the limit.
    let (o, csv) = opts(&dir, "strip.kicad_pcb", &with("70"), 100.0);
    assert_eq!(error(&o).code, "E0911");
    let t = table(&csv);
    assert!(t.rows.len() > 5, "{}", t.rows.len());
    let max = t.column("max_c");
    assert!(max.windows(2).all(|w| w[0] < w[1]) && max.iter().all(|t| *t <= 1000.0));
    let time = t.column("t_s");
    assert_eq!(time[3], 0.3);
}

#[test]
fn c9_dt_must_be_above_zero() {
    let dir = Dir::new("th-c9");
    for dt in ["0", "-1.5"] {
        let (o, csv) = opts(
            &dir,
            "strip.kicad_pcb",
            &format!("[thermal]\ndt = {dt}\n{STRIP}"),
            1.0,
        );
        let e = error(&o);
        assert_eq!(
            (e.to_string().as_str(), e.exit),
            ("error E0912: dt must be > 0", 1)
        );
        assert!(!csv.exists());
    }
}

#[test]
fn c14_unknown_names() {
    let dir = Dir::new("th-c14");
    let source = "[[heat_source]]\nref = \"X9\"\npower_w = 1.0\n";
    let pad = "[[fixed_temperature]]\nname = \"a\"\npad = \"X9.1\"\n";
    let layer =
        "[[fixed_temperature]]\nname = \"a\"\nlayer = \"In3.Cu\"\nfrom = [0, 0]\nto = [1, 1]\n";
    for (text, want) in [
        (source, "error E0703: unknown ref 'X9'"),
        (pad, "error E0703: unknown pad 'X9.1'"),
        (layer, "error E0703: unknown layer 'In3.Cu'"),
    ] {
        let (o, csv) = opts(&dir, "strip.kicad_pcb", text, 1.0);
        let e = error(&o);
        assert_eq!((e.to_string().as_str(), e.exit), (want, 1));
        assert!(!csv.exists());
    }
}

#[test]
fn e0910_when_current_and_temperature_do_not_fit() {
    let dir = Dir::new("th-e0910");
    // Close to the current at which the strip runs away, every round adds nearly as much as the last.
    let text = |amps: f64, dt: f64| {
        let strip = STRIP.replace("current = 1.0", &format!("current = {amps:?}"));
        format!("[dc]\ngrid_mm = 1.0\n\n[thermal]\nambient_c = -100\nemissivity = 0\ndt = {dt:?}\n\n{strip}")
    };
    let (mut o, csv) = opts(&dir, "strip.kicad_pcb", &text(AMPS_E0910, 1e4), 2e4);
    let e = error(&o);
    assert_eq!(
        (e.to_string().as_str(), e.exit),
        (
            "error E0910: electro-thermal coupling did not converge at t = 10000 s",
            1
        )
    );
    assert_eq!(table(&csv).rows.len(), 1);
    o.t_end = None;
    o.steady = true;
    assert_eq!(
        error(&o).to_string(),
        "error E0910: electro-thermal coupling did not converge in the steady state"
    );
    // Short steps fit.
    let (o, _) = opts(&dir, "strip.kicad_pcb", &text(AMPS_E0910, 1.0), 10.0);
    assert!(json(&o)["results"]["coupling_rounds"].as_i64() < Some(10));
}

/// Current of the strip with a gain of about 0.9 per round.
const AMPS_E0910: f64 = 25.0;

// ---- The viewer.

fn view_data(html: &str) -> Value {
    let start = r#"<script type="application/json" id="data">"#;
    let a = html.find(start).expect("data element") + start.len();
    let b = a + html[a..].find("</script>").expect("end of data");
    serde_json::from_str(&html[a..b]).expect("data JSON")
}

fn f32s(v: &Value) -> Vec<f64> {
    let digit = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let text = v.as_str().expect("base64").trim_end_matches('=');
    let mut bits = (0u32, 0);
    let mut bytes = Vec::new();
    for c in text.bytes() {
        bits = (bits.0 << 6 | u32::from(digit(c)), bits.1 + 6);
        if bits.1 >= 8 {
            bits.1 -= 8;
            bytes.push((bits.0 >> bits.1) as u8);
        }
    }
    let four = bytes.chunks_exact(4);
    four.map(|b| f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])))
        .collect()
}

#[test]
fn c17_view_has_the_temperature_and_a_time_slider() {
    let dir = Dir::new("th-c17");
    let text = format!(
        "[dc]\ngrid_mm = 1.0\n\n[thermal]\ndt = 5\nsave_every = 20\n\n{FAN}\n\
         [[heat_source]]\nref = \"J3\"\npower_w = 0.5\n"
    );
    let (mut o, csv) = opts(&dir, "fan_asym.kicad_pcb", &text, 50.0);
    let html = dir.path().join("v.html");
    o.view = Some(html.clone());
    o.steady = true;
    json(&o);
    let page = fs::read_to_string(&html).expect("view");
    // Self-contained, with the slider and the switch.
    for part in [
        "Content-Security-Policy",
        "<input type=\"range\" id=\"time\"",
        "id=\"show-t\" checked",
        "slider.addEventListener(\"input\"",
    ] {
        assert!(page.contains(part), "{part}");
    }
    let d = view_data(&page);
    let th = &d["thermal"];
    // 0, 20, 40, the end, the steady state.
    let times: Vec<Option<f64>> = th["times"]
        .as_array()
        .expect("times")
        .iter()
        .map(Value::as_f64)
        .collect();
    assert_eq!(times, [Some(0.0), Some(20.0), Some(40.0), Some(50.0), None]);
    let cells = d["nx"].as_u64().expect("nx") * d["ny"].as_u64().expect("ny") * 2;
    let table = table(&csv);
    let rows = [0, 4, 8, 10, 11];
    let parts = th["parts"].as_array().expect("parts");
    let j3 = parts.iter().find(|p| p["name"] == "J3").expect("J3");
    assert_eq!((&j3["layer"], &j3["box"][0]), (&0.into(), &35.0.into()));
    let mut high: f64 = 0.0;
    for (k, row) in rows.into_iter().enumerate() {
        let t = f32s(&th["t"][k]);
        assert_eq!(t.len() as u64, cells);
        let max = t.iter().copied().fold(0.0, f64::max);
        assert!((max - table.column("max_c")[row]).abs() < 1e-3, "{k}");
        assert_eq!(j3["t_c"][k].as_f64(), Some(table.column("T(J3)")[row]));
        high = high.max(max);
    }
    assert!((th["max_c"].as_f64().expect("max") - high).abs() < 1e-3);

    // The view of `field` has no temperature.
    let mut o = Options::new("field", &o.board);
    o.view = Some(html.clone());
    run(&o).expect("field");
    let page = fs::read_to_string(&html).expect("view");
    assert_eq!(view_data(&page)["thermal"], Value::Null);
    assert!(page.contains("<span id=\"thermal\" hidden>"));
}

#[test]
fn view_without_a_current() {
    let dir = Dir::new("th-view0");
    let text = format!("[dc]\ngrid_mm = 1.0\n\n{FIN}");
    let (mut o, _) = opts(&dir, "fin.kicad_pcb", &text, 1.0);
    let html = dir.path().join("v.html");
    o.view = Some(html.clone());
    let v = json(&o);
    assert_eq!(v["results"]["currents"], Value::Array(Vec::new()));
    let d = view_data(&fs::read_to_string(&html).expect("view"));
    assert_eq!(
        (&d["ref"], &d["j_max"]),
        (&"no current".into(), &0.0.into())
    );
    assert!(f32s(&d["v"]).iter().all(|v| v.is_nan()));
    let hot = f32s(&d["thermal"]["t"][10]);
    assert!(hot.iter().copied().fold(0.0, f64::max) > 26.0);
}

// ---- Model details and errors.

#[test]
fn board_shape_and_cutout() {
    // L-shape of 20 x 20 mm without its lower right quarter, with a hole of 4 x 4 mm.
    let dir = Dir::new("th-shape");
    let mut text = bare(20.0, 20.0);
    let rect = "(gr_rect (start 0 0) (end 20 20) (stroke (width 0.05) (type solid)) (fill no) \
                (layer \"Edge.Cuts\"))";
    let poly = "(gr_poly (pts (xy 0 0) (xy 20 0) (xy 20 10) (xy 10 10) (xy 10 20) (xy 0 20)) \
                (stroke (width 0.05) (type solid)) (fill no) (layer \"Edge.Cuts\"))\n\
                (gr_rect (start 2 2) (end 6 6) (stroke (width 0.05) (type solid)) (fill no) \
                (layer \"Edge.Cuts\"))";
    text = changed(&text, rect, poly);
    let path = dir.write("l.kicad_pcb", &text);
    let case = Case::new(
        &dir,
        &path,
        "[dc]\ngrid_mm = 1.0\n\n[thermal]\nstart_c = 50\n",
    );
    let thermal = case.thermal();
    let cells = thermal.model.board.iter().filter(|b| **b).count();
    assert_eq!(cells, 2 * (400 - 100 - 16));
    assert!(thermal.warnings.is_empty(), "{:?}", thermal.warnings);
    let all = states(&thermal, 1.0);
    assert!(all.iter().all(|s| s.balance.error() < ENERGY_LIMIT));
    assert!(all[0].temperature[thermal.grid().index(0, 3, 3)].is_nan());
    // An open outline is no error here: the box counts, with a warning.
    let open = changed(
        &text,
        "(gr_poly",
        "(gr_line (start 30 0) (end 30 5) (layer \"Edge.Cuts\"))\n(gr_poly",
    );
    let path = dir.write("open.kicad_pcb", &open);
    let case = Case::new(&dir, &path, "[dc]\ngrid_mm = 1.0\n");
    assert_eq!(
        case.thermal().warnings,
        ["board outline is not closed at (30.0000, 0.0000) mm; the box of the grid counts as board"]
    );
}

#[test]
fn a_via_carries_heat_through_the_board() {
    let dir = Dir::new("th-via");
    let below = |text: &str| -> f64 {
        let path = dir.write("v.kicad_pcb", text);
        let case = Case::new(&dir, &path, "");
        case.thermal().model.below.iter().sum()
    };
    let text = fs::read_to_string(fixture("tracks_only.kicad_pcb")).expect("board");
    let with = below(&text);
    let drill = "(drill 0.3)";
    assert_eq!(text.matches(drill).count(), 2);
    let without = below(&text.replace(drill, "(drill 0)"));
    // Hand value: 2 barrels, 0.3 mm outside, 25 um thick, 1.6 mm long.
    let ring = PI * (powi(0.15e-3, 2) - powi(0.125e-3, 2));
    let want = 2.0 * 390.0 * ring / 1.6e-3;
    assert!(
        ((with - without) / want - 1.0).abs() < 1e-9,
        "{with} {without} {want}"
    );
    // The FR4 alone: 0.3 W/(m·K), 50 x 20 mm.
    assert!((without / (0.3 * 50e-3 * 20e-3 / 1.6e-3) - 1.0).abs() < 1e-9);
}

#[test]
fn loss_of_an_element_heats_its_pads() {
    let dir = Dir::new("th-element");
    let text = format!(
        "[dc]\ngrid_mm = 1.0\n\n{STRIP}\n[[dc_element]]\nname = \"R9\"\npads = [\"J1.1\", \"J2.1\"]\n\
         resistance = 0.001\n"
    );
    let case = Case::new(&dir, &fixture("strip.kicad_pcb"), &text);
    let all = states(&case.thermal(), 1.0);
    for s in &all {
        assert!(s.balance.error() < ENERGY_LIMIT);
        let own = s.current.as_ref().expect("current").elements[0].loss_w * 0.1;
        assert!(own > 0.2 * s.balance.electrical);
        assert!(((s.joule + own) / s.balance.electrical - 1.0).abs() < ENERGY_LIMIT);
    }
}

#[test]
fn wrong_config_values() {
    let dir = Dir::new("th-config");
    let fixed = "[[fixed_temperature]]\nname = \"a\"\n";
    for (text, want) in [
        ("[thermal]\nemissivity = 1.5\n", "E0705: invalid config C:2: emissivity must be at most 1"),
        ("[thermal]\nh = -1\n", "E0705: invalid config C:2: h must be a number >= 0"),
        ("[thermal]\nk_fr4_through = 0\n", "E0705: invalid config C:2: k_fr4_through must be a number > 0"),
        ("[thermal]\ndt = \"x\"\n", "E0705: invalid config C:2: 'dt' must be a number"),
        ("[thermal]\nsave_every = 0\n", "E0705: invalid config C:2: save_every must be a number > 0"),
        ("[thermal]\nstart_c = 1200\n", "E0705: invalid config C:1: start_c must be above -273.15 and at most 1000"),
        ("[thermal]\npng_range_c = [50, 20]\n", "E0705: invalid config C:2: png_range_c must be [lowest, highest] in degrees"),
        (
            "[thermal]\nambient_c = -100\ntempco = 0.01\n",
            "E0705: invalid config C: with tempco 0.01 the copper has no resistance at -100 °C",
        ),
        ("[thermal]\ncolour = 1\n", "E0702: unknown key 'colour' in C:2"),
        ("[[heat_source]]\nref = \"J1\"\n", "E0705: invalid config C:1: heat_source 'J1' needs 'power_w'"),
        ("[[heat_source]]\nref = \"J1\"\npower_w = 0\n", "E0705: invalid config C:1: power_w must be a number > 0"),
        (
            "[[heat_source]]\nref = \"J1\"\npower_w = 1\n[[heat_source]]\nref = \"J1\"\npower_w = 1\n",
            "E0705: invalid config C:4: heat_source 'J1' given twice",
        ),
        (fixed, "E0705: invalid config C:1: fixed_temperature 'a' needs 'pad' or 'layer' with 'from' and 'to'"),
        (
            "[[fixed_temperature]]\nname = \"a\"\npad = \"J1.1\"\n[[fixed_temperature]]\nname = \"a\"\npad = \"J2.1\"\n",
            "E0705: invalid config C:4: fixed_temperature 'a' given twice",
        ),
    ] {
        let (o, _) = opts(&dir, "strip.kicad_pcb", text, 1.0);
        let path = dir.path().join("lohuwika-layout.toml").display().to_string();
        let message = error(&o).to_string().replace(&path, "C");
        assert_eq!(message, format!("error {want}"), "{text}");
    }
}

#[test]
fn setup_errors_are_e0903() {
    let dir = Dir::new("th-setup");
    let hold = |name: &str, x: f64| {
        format!(
            "[[fixed_temperature]]\nname = \"{name}\"\nlayer = \"B.Cu\"\nfrom = [{x:?}, 0]\nto = [{:?}, 5]\n",
            x + 5.0
        )
    };
    let two = hold("a", 0.0) + &hold("b", 3.0);
    let sink = STRIP.split("\n\n").nth(1).expect("sink");
    for (text, want) in [
        (
            hold("far", 500.0),
            "fixed_temperature 'far' touches no cell of the board",
        ),
        (two, "'a' and 'b' hold the same place"),
        (
            "[thermal]\nsave_every = 0.01\n".to_owned(),
            "save_every must not be below dt (0.1 s)",
        ),
        (
            "[thermal]\ndt = 1e-9\nsave_every = 0.1\n".to_owned(),
            "1000000000 time steps; raise dt",
        ),
        (
            sink.to_owned(),
            "dc needs at least one [[dc_source]] in the config",
        ),
    ] {
        let (o, csv) = opts(&dir, "strip.kicad_pcb", &text, 1.0);
        assert_eq!(error(&o).to_string(), format!("error E0903: {want}"));
        assert!(!csv.exists());
    }
    let (mut o, csv) = opts(&dir, "strip.kicad_pcb", "", 1e6);
    let images = dir.path().join("img");
    o.png_dir = Some(images.clone());
    for (every, want) in [
        (0.05, "--png-every must not be below dt (0.1 s)"),
        (1.0, "1000001 images; raise --png-every"),
    ] {
        o.png_every = Some(every);
        assert_eq!(error(&o).to_string(), format!("error E0903: {want}"));
    }
    // LoHuWiKa#372: the count does not wrap to 0. Three images are fine.
    dir.write("lohuwika-layout.toml", "[thermal]\ndt = 1e-30\n");
    (o.png_every, o.t_end) = (Some(1e-30), Some(1.0));
    let want = "error E0903: 18446744073709551615 images; raise --png-every";
    assert_eq!(error(&o).to_string(), want);
    (o.png_every, o.png_dir, o.t_end) = (None, None, Some(1e6));
    let text = "[thermal]\nsave_every = 1\n";
    dir.write("lohuwika-layout.toml", text);
    o.view = Some(dir.path().join("v.html"));
    assert_eq!(
        error(&o).to_string(),
        "error E0903: the view needs 19200038400 temperatures; raise save_every or grid_mm"
    );
    assert!(!csv.exists() && !images.exists());
}

#[test]
fn a_large_grid_is_refused_before_memory_is_used() {
    let dir = Dir::new("th-grid-size");
    let (o, csv) = opts(&dir, "strip.kicad_pcb", "[dc]\ngrid_mm = 0.01\n", 1.0);
    let start = std::time::Instant::now();
    assert_eq!(
        error(&o).to_string(),
        "error E0901: grid has 12000000 cells; raise grid_mm"
    );
    assert!(start.elapsed().as_secs() < 5 && !csv.exists());
}

#[test]
fn e0902_solver_limit() {
    let dir = Dir::new("th-e0902");
    let text = format!("[dc]\nmax_iterations = 1\n\n{FIN}");
    let (o, csv) = opts(&dir, "fin.kicad_pcb", &text, 1.0);
    let e = error(&o);
    assert_eq!(e.code, "E0902");
    assert!(
        e.message.starts_with("solver did not converge (residual "),
        "{e}"
    );
    assert_eq!(table(&csv).rows.len(), 1);
}

#[test]
fn files_that_cannot_be_written_are_e0904() {
    let dir = Dir::new("th-e0904");
    let (o, _) = opts(&dir, "strip.kicad_pcb", "", 1.0);
    let missing = dir.path().join("no").join("x");
    let file = dir.write("file", "x");
    let mut csv = o.clone();
    csv.csv = Some(missing.clone());
    let mut view = o.clone();
    view.view = Some(missing.clone());
    let mut png = o.clone();
    png.png_every = Some(1.0);
    png.png_dir = Some(file.clone());
    for (o, path) in [(csv, &missing), (view, &missing), (png, &file)] {
        let e: LayoutError = error(&o);
        assert_eq!((e.code, e.exit), ("E0904", 1));
        let start = format!("cannot write '{}': ", path.display());
        assert!(e.message.starts_with(&start), "{e}");
    }
}

#[test]
fn options_belong_to_the_tool() {
    let dir = Dir::new("th-options");
    let (all, _) = opts(&dir, "strip.kicad_pcb", STRIP, 1.0);
    let with = |tool: &str, change: &dyn Fn(&mut Options)| {
        let mut o = Options::new(tool, &all.board);
        change(&mut o);
        let e = error(&o);
        assert_eq!((e.code, e.exit), ("E0706", 2), "{e}");
        e.message
    };
    let other =
        "--t-end, --steady, --csv and --png-every are options of the tool thermal, not 'dc'";
    assert_eq!(with("dc", &|o| o.t_end = Some(1.0)), other);
    assert_eq!(with("dc", &|o| o.steady = true), other);
    assert_eq!(with("dc", &|o| o.csv = Some("x.csv".into())), other);
    assert_eq!(with("dc", &|o| o.png_every = Some(1.0)), other);
    let heat = |change: &dyn Fn(&mut Options)| with("thermal", change);
    assert_eq!(heat(&|_| ()), "thermal needs --t-end <s> or --steady");
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(
            heat(&|o| o.t_end = Some(bad)),
            "--t-end must be a number > 0"
        );
    }
    let both = "--png-every <s> and --png-dir <dir> need each other";
    assert_eq!(
        heat(&|o| (o.t_end, o.png_every) = (Some(1.0), Some(1.0))),
        both
    );
    assert_eq!(
        heat(&|o| (o.t_end, o.png_dir) = (Some(1.0), Some("x".into()))),
        both
    );
    let images = |o: &mut Options| {
        (o.steady, o.png_every, o.png_dir) = (true, Some(1.0), Some("x".into()));
    };
    assert_eq!(heat(&images), "--png-every needs --t-end <s>");
}

mod speed_medium {
    use super::*;

    /// Largest [`Balance::error`] in the CSV.
    fn worst(t: &Table) -> f64 {
        t.column("energy_error").into_iter().fold(0.0, f64::max)
    }

    #[test]
    fn c3_energy_balance_of_every_step() {
        let dir = Dir::new("th-c3");
        let text = format!("[dc]\ngrid_mm = 0.5\n\n{FAN}");
        let (o, csv) = opts(&dir, "fan_asym.kicad_pcb", &text, 60.0);
        json(&o);
        let t = table(&csv);
        assert_eq!(t.rows.len(), 601);
        assert!(worst(&t) < ENERGY_LIMIT, "{}", worst(&t));
        // The same from the single terms of the rows.
        let column = |name: &str| t.column(name);
        let [e, p, s, c, r, f] = [
            "electrical_j",
            "parts_j",
            "stored_j",
            "convection_j",
            "radiation_j",
            "fixed_j",
        ]
        .map(column);
        for k in 1..t.rows.len() {
            let input = e[k] + p[k];
            assert!(input > 0.0 && c[k] > 0.0 && r[k] > 0.0);
            assert!(
                (input - s[k] - c[k] - r[k] - f[k]).abs() < ENERGY_LIMIT * input,
                "{k}"
            );
        }
    }

    #[test]
    fn c4_hot_copper_evens_the_currents() {
        let dir = Dir::new("th-c4");
        let text = format!("[dc]\ngrid_mm = 0.5\n\n[thermal]\ndt = 1\n\n{FAN}");
        let (o, csv) = opts(&dir, "fan_asym.kicad_pcb", &text, 300.0);
        json(&o);
        let t = table(&csv);
        let i: Vec<Vec<f64>> = (1..=4).map(|k| t.column(&format!("I(out{k})"))).collect();
        let last = t.rows.len() - 1;
        // More than any error of the solver (C5).
        assert!(
            i[0][last] < i[0][0] * (1.0 - 1e-5),
            "{} {}",
            i[0][0],
            i[0][last]
        );
        assert!(i[1..]
            .iter()
            .all(|b| b[last] < i[0][last] && b[last] > b[0]));
        assert!(worst(&t) < ENERGY_LIMIT);
    }

    #[test]
    fn c12_a_closed_board_stores_all_heat() {
        let dir = Dir::new("th-c12");
        let text = FIN.replace("[thermal]\n", "[thermal]\nh = 0\n");
        let case = Case::new(&dir, &fixture("fin.kicad_pcb"), &text);
        let all = states(&case.thermal(), 10.0);
        assert_eq!(all.len(), 100);
        // 1 W for 10 s, from the config.
        let stored = sum(&all, |b| b.stored);
        assert!((stored / 10.0 - 1.0).abs() < ENERGY_LIMIT, "{stored}");
        assert_eq!(sum(&all, |b| b.convection + b.radiation + b.fixed), 0.0);
        // With air the same check finds the heat that leaves.
        let open = Case::new(&dir, &fixture("fin.kicad_pcb"), FIN);
        let open = states(&open.thermal(), 10.0);
        assert!(sum(&open, |b| b.stored) < 9.99);
        // No steady state without an exit for the heat.
        let e = case.thermal().run(None, true, &mut |_| Ok(()));
        assert_eq!(
            e.expect_err("closed").to_string(),
            "error E0903: no steady state: no heat leaves the board (h and emissivity are 0, no \
             [[fixed_temperature]])"
        );
    }
}
