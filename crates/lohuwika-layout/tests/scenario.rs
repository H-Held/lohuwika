// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#039: fuse cascade scenarios (eval C1 to C15).
//!
//! Runtimes, release, 4 cores: `speed_medium` 26 to 55 s each, `speed_slow` 43 to 146 s each.

mod common;
#[path = "../examples/make_fuse_board.rs"]
mod make_fuse_board;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::Dir;
use lohuwika_layout::scenario::check::{self, by_distance, physics, spread};
use lohuwika_layout::scenario::config::Scenario;
use lohuwika_layout::scenario::fuse::{advance, resistance};
use lohuwika_layout::scenario::{run, simulate, Input, Log};
use lohuwika_layout::{LayoutError, EXIT_FINDINGS, EXIT_OK};
use lohuwika_libformat::part::fuse::FuseElement;
use make_fuse_board::{board, files, Screw, CONFIG};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn example(name: &str) -> PathBuf {
    repo().join("examples/fuse-cascade").join(name)
}

/// The scenario file `name` of the example with changed text, next to copies of its board and config.
fn changed(dir: &Dir, name: &str, edits: &[(&str, &str)]) -> PathBuf {
    for (file, text) in files() {
        dir.write(file, &text);
    }
    let mut text = fs::read_to_string(example(name)).expect("scenario");
    let library = repo().join("library").to_string_lossy().replace('\\', "/");
    for (from, to) in [("../../library", &library[..])].iter().chain(edits) {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text = text.replace(from, to);
    }
    dir.write(name, &text)
}

fn log(path: &Path) -> (Scenario, Log) {
    let s = Scenario::read(path).unwrap_or_else(|e| panic!("{e}"));
    let input = Input::read(&s).unwrap_or_else(|e| panic!("{e}"));
    let log = simulate(&s, &input).unwrap_or_else(|e| panic!("{e}"));
    (s, log)
}

/// Text of the checks that failed.
fn failed(s: &Scenario, log: &Log) -> Vec<String> {
    let all = check::all(s, log).into_iter();
    all.filter_map(|c| c.failed.map(|why| format!("{}: {why}", c.name)))
        .collect()
}

fn blown(log: &Log) -> Vec<&str> {
    log.blows
        .iter()
        .map(|b| log.names[b.fuse].as_str())
        .collect()
}

/// Two fuses, coarse grid: small enough for a test of a second.
const SMALL: &str = "\
board = \"small.kicad_pcb\"
config = \"small.toml\"
t_end = 60.0

[source]
pad = \"J1.1\"
current_a = 80.0

[fuses]
part = \"LIB/parts/protection/generic_fuse_blade_regular.toml\"
rating_a = 25
refs = [\"F1\", \"F2\"]

[expect]
blown = \"all\"
";

fn small(dir: &Dir, edits: &[(&str, &str)]) -> PathBuf {
    dir.write("small.kicad_pcb", &board(2, Screw::Edge));
    let coarse = CONFIG.replace("grid_mm = 2.0", "grid_mm = 4.0");
    dir.write("small.toml", &coarse);
    let library = repo().join("library").to_string_lossy().replace('\\', "/");
    let mut text = SMALL.replace("LIB", &library);
    for (from, to) in edits {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text = text.replace(from, to);
    }
    dir.write("case.toml", &text)
}

fn refused(path: &Path) -> LayoutError {
    match run(path, None) {
        Err(e) => e,
        Ok(o) => panic!("ran: {}", o.stdout),
    }
}

const FUSE: FuseElement = FuseElement {
    rating_a: 25.0,
    r_cold: 2.52e-3,
    c_th: 9.353e-3,
    r_th: 66.29,
    t_melt: 419.5,
    tempco: 0.0039,
};

/// Time to the melting temperature in steps of `dt`, straight line inside the last one.
fn time_to_melt(amps: f64, dt: f64) -> f64 {
    let (mut t, mut now) = (25.0, 0.0);
    loop {
        let next = advance(&FUSE, amps, 25.0, t, dt);
        if next >= FUSE.t_melt {
            return now + dt * (FUSE.t_melt - t) / (next - t);
        }
        assert!(now < 100.0, "does not melt");
        (t, now) = (next, now + dt);
    }
}

#[test]
fn the_element_blows_when_the_fuse_part_blows() {
    // `t_blow` is the formula of the part (LoHuWiKa#038), tested there against the engine.
    for multiple in [1.35, 1.6, 2.0, 3.5] {
        let t = time_to_melt(25.0 * multiple, 1e-3);
        let part = FUSE.t_blow(multiple, 25.0);
        assert!((t / part - 1.0).abs() < 1e-3, "{multiple}: {t} s, {part} s");
    }
}

#[test]
fn the_element_settles_below_the_blowing_current() {
    // Balance: I² r_cold (1 + a (T - 25)) = (T - 25) / r_th.
    let p = 25.0 * 25.0 * FUSE.r_cold * FUSE.r_th;
    let end = 25.0 + p / (1.0 - p * FUSE.tempco);
    let t = advance(&FUSE, 25.0, 25.0, 25.0, 100.0);
    assert!((t - end).abs() < 1e-6, "{t} {end}");
    assert!(t < FUSE.t_melt);
    // Cooling without current, and the limit of the part far above melting.
    assert!((advance(&FUSE, 0.0, 25.0, 300.0, 100.0) - 25.0).abs() < 1e-6);
    let hot = advance(&FUSE, 1e4, 25.0, 25.0, 10.0);
    assert_eq!(hot, 25.0 + 3.0 * FUSE.t_melt);
    assert_eq!(resistance(&FUSE, 25.0), FUSE.r_cold);
}

#[test]
fn c10_generator_writes_the_files_of_the_example() {
    for (name, text) in files() {
        let saved = fs::read_to_string(example(name)).expect(name);
        assert!(saved == text, "{name} is not what make_fuse_board writes");
        assert_eq!(files().iter().find(|f| f.0 == name).expect(name).1, text);
    }
    for (name, fuses, screw_x) in [
        ("sym.kicad_pcb", 10, 104.0),
        ("edge.kicad_pcb", 10, 14.0),
        ("n8.kicad_pcb", 8, 84.0),
    ] {
        let (b, _) = lohuwika_layout::board::read(&example(name)).expect(name);
        let at = |pad: &str| b.pad(pad).unwrap_or_else(|| panic!("{pad}")).1.pos;
        assert_eq!(at("J1.1").0, screw_x);
        for k in 1..=fuses {
            assert_eq!(at(&format!("F{k}.1")).0, 14.0 + 20.0 * (k - 1) as f64);
        }
        assert!(b.pad(&format!("F{}.1", fuses + 1)).is_none());
        let text = fs::read_to_string(example(name)).expect(name);
        assert_eq!(text.matches("own:Fuse_Blade_Regular").count(), fuses);
        assert_eq!(text.matches("(value").count(), 0);
        assert_eq!(text.matches("\"25A\"").count(), fuses);
        let copper = "(type \"copper\") (thickness 0.07)";
        assert_eq!(text.matches(copper).count(), 2);
    }
}

#[test]
fn c11_a_moved_fuse_is_not_the_generated_board() {
    let made = board(10, Screw::Edge);
    let moved = made.replace("(at 54 118)", "(at 54.5 118)");
    assert_ne!(moved, made);
    assert_eq!(made, board(10, Screw::Edge));
}

#[test]
fn c8_small_board_writes_the_whole_report() {
    let dir = Dir::new("scenario_report");
    let o = run(&small(&dir, &[]), None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(o.exit, EXIT_OK, "{}", o.stdout);
    let out = dir.path().join("case-report");
    let md = fs::read_to_string(out.join("report.md")).expect("report.md");
    for part in [
        "Result: **passed**",
        "| 1 | F1 |",
        "| 2 | F2 |",
        "## Over time",
        "(currents.svg)",
        "(cascade.svg)",
        "(blow_01_F1.png)",
        "(blow_02_F2.png)",
        "(log.csv)",
    ] {
        assert!(md.contains(part), "{part} is not in\n{md}");
    }
    for name in ["currents.svg", "cascade.svg"] {
        let svg = fs::read_to_string(out.join(name)).expect(name);
        assert_eq!(svg.matches("<path d=\"M").count() - grid_lines(&svg), 2);
    }
    for name in ["blow_01_F1.png", "blow_02_F2.png", "end.png"] {
        let png = fs::read(out.join(name)).expect(name);
        assert!(png.starts_with(b"\x89PNG"), "{name}");
    }
    // A later run without a blow leaves no map of this one.
    let cool = small(&dir, &[("80.0", "20.0"), ("\"all\"", "\"none\"")]);
    assert_eq!(run(&cool, None).expect("runs").exit, EXIT_OK);
    assert!(!out.join("blow_01_F1.png").exists());
    let md = fs::read_to_string(out.join("report.md")).expect("report.md");
    assert!(md.contains("## Blown fuses\n\nNone."), "{md}");
}

fn grid_lines(svg: &str) -> usize {
    svg.matches("stroke=\"#ddd\"").count()
}

#[test]
fn report_and_output_tell_proven_from_assumed_values() {
    let dir = Dir::new("scenario_values");
    let o = run(&small(&dir, &[]), None).unwrap_or_else(|e| panic!("{e}"));
    let line = "fuse values: 5 from datasheets (time limits), 5 assumed (r_cold, r_th, c_th, t_melt, tempco); no measured fuse";
    assert!(o.stdout.contains(line), "{}", o.stdout);
    let md = fs::read_to_string(dir.path().join("case-report/report.md")).expect("report.md");
    let row = |start: &str| {
        let mut rows = md.lines().filter(|l| l.starts_with(start));
        let row = rows
            .next()
            .unwrap_or_else(|| panic!("no row {start} in\n{md}"));
        assert!(rows.next().is_none(), "{start}");
        row.to_owned()
    };
    for (multiple, amps) in [
        ("1.1", "27.5"),
        ("1.35", "33.75"),
        ("1.6", "40"),
        ("2", "50"),
        ("3.5", "87.5"),
    ] {
        let row = row(&format!(
            "| time to blow at {multiple} × rated current ({amps} A)"
        ));
        assert!(row.contains("| datasheet | ISO 8820-3"), "{row}");
        assert!(!row.contains("assumed"), "{row}");
    }
    for name in ["r_cold", "r_th", "c_th", "t_melt", "tempco"] {
        let row = row(&format!("| `{name}`"));
        assert!(row.contains("| **assumed** | Own fit"), "{row}");
    }
}

#[test]
fn a_failed_expectation_is_exit_3() {
    let dir = Dir::new("scenario_failed");
    let path = small(&dir, &[("\"all\"", "\"none\"\nfirst = \"F2\"")]);
    let o = run(&path, None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(o.exit, EXIT_FINDINGS);
    for line in [
        "scenario case: failed\n",
        "FAIL  no fuse blows: 2 blew\n",
        "FAIL  F2 blows first: F1 blew first\n",
    ] {
        assert!(o.stdout.contains(line), "{line} not in {}", o.stdout);
    }
    let md = fs::read_to_string(dir.path().join("case-report/report.md")).expect("report.md");
    assert!(md.contains("Result: **failed**"), "{md}");
}

#[test]
fn a_board_above_1000_degrees_is_an_error_and_in_the_report() {
    let dir = Dir::new("scenario_hot");
    let edit = [("= 80.0", "= 40.0\ncontact_ohm = 5.0")];
    let e = refused(&small(&dir, &edit));
    assert_eq!(e.code, "E0911", "{e}");
    let md = fs::read_to_string(dir.path().join("case-report/report.md")).expect("report.md");
    assert!(md.contains("Result: **failed**"), "{md}");
    assert!(md.contains("The run stopped with `error E0911"), "{md}");
}

/// The small scenario with air of `ambient` °C around board and elements, and `amps`.
fn in_hot_air(dir: &Dir, ambient: f64, amps: f64) -> PathBuf {
    let current = format!("= {amps}");
    let edits = [
        ("= 80.0", &current[..]),
        ("\n[expect]", "ambient_from_board = false\n\n[expect]"),
    ];
    let path = small(dir, &edits);
    let config = dir.path().join("small.toml");
    let text = fs::read_to_string(&config).expect("config");
    let hot = text.replace("ambient_c = 25.0", &format!("ambient_c = {ambient}"));
    assert_ne!(text, hot);
    fs::write(config, hot).expect("config");
    path
}

/// LoHuWiKa#397 C1: before, E0902 with 80 A and E0910 with 0.001 A.
#[test]
fn t397_c1_fuses_above_the_melting_point_are_blown_at_the_start() {
    let dir = Dir::new("scenario_hot_air");
    for ambient in [419.5, 419.76, 450.0, 500.0] {
        for amps in [80.0, 0.001] {
            let path = in_hot_air(&dir, ambient, amps);
            let (s, log) = log(&path);
            assert_eq!(log.error, None, "{ambient} °C, {amps} A");
            assert_eq!(blown(&log), ["F1", "F2"], "{ambient} °C, {amps} A");
            assert!(log.blows.iter().all(|b| b.t_s == 0.0));
            assert_eq!(log.rows.len(), 1, "the run ends at 0");
            assert_eq!(failed(&s, &log), [""; 0]);
        }
    }
    let o = run(&in_hot_air(&dir, 450.0, 80.0), None).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(o.exit, EXIT_OK, "{}", o.stdout);
    let folder = dir.path().join("case-report");
    for file in ["report.md", "currents.svg", "cascade.svg", "log.csv"] {
        let text = fs::read_to_string(folder.join(file)).expect(file);
        assert!(!text.contains("NaN") && !text.contains("inf"), "{file}");
    }
}

/// LoHuWiKa#397 C3: just below it nothing opens, and 0.001 A do not heat.
#[test]
fn t397_c3_fuses_below_the_melting_point_stay() {
    let dir = Dir::new("scenario_warm_air");
    let (_, log) = log(&in_hot_air(&dir, 419.4, 0.001));
    assert_eq!(log.error, None);
    assert_eq!(blown(&log), [""; 0]);
    assert_eq!(log.rows.last().expect("rows").t_s, 60.0);
}

/// LoHuWiKa#397 C2: the pads of F1 are held above the melting point, F2 is cold.
#[test]
fn t397_c2_only_the_hot_one_of_two_is_blown_at_the_start() {
    let dir = Dir::new("scenario_one_hot");
    let path = small(&dir, &[("= 80.0", "= 10.0"), ("= 60.0", "= 0.5")]);
    let config = dir.path().join("small.toml");
    let mut text = fs::read_to_string(&config).expect("config");
    for pad in ["F1.1", "F1.2"] {
        text += &format!(
            "\n[[fixed_temperature]]\nname = \"{pad}\"\npad = \"{pad}\"\ntemperature_c = 450.0\n"
        );
    }
    fs::write(config, text).expect("config");
    let (_, log) = log(&path);
    assert_eq!(log.error, None);
    assert_eq!(blown(&log), ["F1"]);
    assert_eq!(log.blows[0].t_s, 0.0);
    // The same time twice: before and after the current has moved.
    let [first, second] = &log.rows[..2] else {
        panic!("{} rows", log.rows.len())
    };
    assert_eq!((first.t_s, second.t_s), (0.0, 0.0));
    assert!(first.current_a[0] > 1.0 && second.current_a[0] < 1e-6);
    assert!((second.current_a[1] - 10.0).abs() < 1e-3, "{second:?}");
}

#[test]
fn c14_missing_scenario_names_the_file() {
    let dir = Dir::new("scenario_missing");
    let e = refused(&dir.path().join("missing.toml"));
    assert_eq!(e.code, "E0705", "{e}");
    assert_ne!(e.exit, EXIT_OK);
    assert!(e.to_string().contains("missing.toml"), "{e}");
    assert!(!dir.path().join("missing-report").exists());
}

#[test]
fn wrong_scenario_files() {
    let dir = Dir::new("scenario_wrong");
    for (from, to, code, text) in [
        ("t_end = 60.0", "t_end = 0", "E0705", "t_end"),
        ("t_end = 60.0", "", "E0705", "'t_end' missing"),
        ("[source]", "[sauce]", "E0702", "unknown key 'sauce'"),
        (
            "[expect]",
            "[expect]\nlast = \"F1\"",
            "E0702",
            "unknown key 'last'",
        ),
        (
            "\"all\"",
            "\"some\"",
            "E0705",
            "blown must be \"none\" or \"all\"",
        ),
        (
            "\"all\"",
            "\"all\"\nfirst = \"F9\"",
            "E0705",
            "first: 'F9' is none of the fuses",
        ),
        (
            "\"F1\", \"F2\"",
            "\"F1\", \"F1\"",
            "E0705",
            "fuse 'F1' given twice",
        ),
        ("\"F1\", \"F2\"", "", "E0705", "[fuses] needs 'refs'"),
        ("\"F2\"", "\"F7\"", "E0703", "F7.1"),
        ("\"J1.1\"", "\"J9.1\"", "E0703", "J9.1"),
        ("= 80.0", "= -1.0", "E0705", "current_a"),
        (
            "= 80.0",
            "= 80.0\ncontact_ohm = -1.0",
            "E0705",
            "contact_ohm must be a number >= 0",
        ),
        (
            "rating_a = 25",
            "rating_a = 24",
            "E0920",
            "rating 24 A not available",
        ),
        (
            "rating_a = 25",
            "rating_a = 0",
            "E0922",
            "rating must be > 0",
        ),
        (
            "generic_fuse_blade_regular",
            "generic_fuse_of_nobody",
            "E0903",
            "generic_fuse_of_nobody",
        ),
    ] {
        let e = refused(&small(&dir, &[(from, to)]));
        assert_eq!(e.code, code, "{to}: {e}");
        assert!(e.to_string().contains(text), "{to}: {e}");
        assert!(!dir.path().join("case-report").exists(), "{to}");
    }
}

#[test]
fn sources_in_the_config_are_refused() {
    let dir = Dir::new("scenario_two_sources");
    let path = small(&dir, &[]);
    let config =
        format!("{CONFIG}\n[[dc_source]]\nname = \"more\"\npad = \"J1.1\"\ncurrent = 1.0\n");
    dir.write("small.toml", &config);
    let e = refused(&path);
    assert_eq!(e.code, "E0903", "{e}");
    let text = "must have no [[dc_source]] and no [[dc_element]]";
    assert!(e.to_string().contains(text), "{e}");
}

#[test]
fn physics_checks_find_a_wrong_log() {
    let dir = Dir::new("scenario_physics");
    let (s, good) = log(&small(&dir, &[]));
    assert_eq!(failed(&s, &good), Vec::<String>::new());
    // A state with F1 blown, as the run would write it.
    let mut good = good;
    let after = good.rows.len();
    let mut row = good.rows[1].clone();
    row.blown = vec![true, false];
    row.current_a = vec![1e-11, 80.0];
    good.rows.push(row);
    assert!(physics(&good).iter().all(|c| c.failed.is_none()));
    let wrong = |edit: &dyn Fn(&mut Log)| {
        let mut l = good.clone();
        edit(&mut l);
        let bad: Vec<String> = physics(&l).into_iter().filter_map(|c| c.failed).collect();
        assert_eq!(bad.len(), 1, "{bad:?}");
        bad[0].clone()
    };
    // Eval C13 (R4).
    let text = wrong(&|l| l.rows[after].current_a[0] = 1e-3);
    assert!(text.contains("blown fuse F1 carries 1e-3 A"), "{text}");
    let text = wrong(&|l| l.rows[after].current_a[1] *= 1.002);
    assert!(text.contains("source 80 A"), "{text}");
    let text = wrong(&|l| l.rows[1].energy_error = 2e-6);
    assert!(text.contains("of the energy is missing"), "{text}");
}

#[test]
fn order_may_swap_neighbours_after_the_second_blow_only() {
    let dir = Dir::new("scenario_order");
    let (_, mut l) = log(&small(&dir, &[("t_end = 60.0", "t_end = 0.001")]));
    l.names = (1..=5).map(|k| format!("F{k}")).collect();
    l.distance_mm = vec![1.0, 2.0, 3.0, 4.0, 5.0];
    for good in [[0, 1, 2, 3, 4], [0, 1, 3, 2, 4], [0, 1, 2, 4, 3]] {
        assert_eq!(by_distance(&l, &good), None);
    }
    for (bad, text) in [
        ([1, 0, 2, 3, 4], "F2 blew as number 1"),
        ([0, 2, 1, 3, 4], "F3 blew as number 2"),
        ([0, 1, 4, 3, 2], "F5 blew as number 3"),
    ] {
        assert_eq!(by_distance(&l, &bad).as_deref(), Some(text));
    }
}

/// Runtime limit of R7 for `edge`.
const LIMIT: Duration = Duration::from_secs(30 * 60);

fn in_time(took: Duration, limit: Duration) -> Result<(), String> {
    if took <= limit {
        return Ok(());
    }
    let (took, limit) = (took.as_secs_f64(), limit.as_secs_f64());
    Err(format!("runtime {took:.0} s, limit {limit:.0} s"))
}

#[test]
fn c15_a_runtime_above_the_limit_is_found() {
    let took = Duration::from_secs(68);
    assert_eq!(in_time(took, LIMIT), Ok(()));
    let e = in_time(took, Duration::from_secs(1)).expect_err("above the limit");
    assert_eq!(e, "runtime 68 s, limit 1 s");
}

mod speed_medium {
    use super::*;

    #[test]
    fn c12_a_screw_20_mm_off_the_centre_fails_the_equality() {
        let dir = Dir::new("scenario_c12");
        let short = ("t_end = 600.0", "t_end = 5.0");
        let (s, l) = log(&changed(&dir, "sym.toml", &[short]));
        assert_eq!(failed(&s, &l), Vec::<String>::new());
        let path = changed(&dir, "sym.toml", &[short]);
        let made = board(10, Screw::Centre);
        let moved = made.replace("(at 104 16)", "(at 124 16)");
        assert_ne!(moved, made);
        dir.write("sym.kicad_pcb", &moved);
        let (s, l) = log(&path);
        let bad = failed(&s, &l);
        assert_eq!(bad.len(), 1, "{bad:?}");
        assert!(bad[0].starts_with("currents equal within 1 %"), "{bad:?}");
    }

    #[test]
    fn c3_without_the_coupling_the_times_change() {
        let dir = Dir::new("scenario_c3");
        let path = changed(
            &dir,
            "edge.toml",
            &[
                ("ambient_from_board = true ", "ambient_from_board = false "),
                ("t_end = 600.0", "t_end = 10.0"),
            ],
        );
        dir.write("lohuwika-layout.toml", &format!("{CONFIG}tempco = 0.0\n"));
        let (_, l) = log(&path);
        // With the coupling fuse 1 blows at EDGE_S.
        assert!(l.blows.first().map_or(true, |b| b.t_s > 1.1 * EDGE_S[0]));
    }

    #[test]
    fn c4_equal_currents_fail_the_checks_of_edge() {
        let dir = Dir::new("scenario_c4");
        let path = changed(&dir, "edge.toml", &[("t_end = 600.0", "t_end = 10.0")]);
        // Hardly any resistance in the copper: every fuse gets 30 A.
        let thick = board(10, Screw::Edge).replace("(thickness 0.07)", "(thickness 7)");
        dir.write("edge.kicad_pcb", &thick);
        let (s, l) = log(&path);
        // Far below the 9.8 % that the real copper gives.
        assert!(spread(&l).0 < 2e-3, "{:?}", spread(&l));
        let bad = failed(&s, &l);
        assert!(
            bad.iter().any(|b| b.starts_with("F1 blows first")),
            "{bad:?}"
        );
    }

    #[test]
    fn c13_with_a_centred_screw_fuse_1_is_not_the_first() {
        let dir = Dir::new("scenario_c13");
        let edits = [("edge.kicad_pcb", "sym.kicad_pcb"), ("600.0", "10.0")];
        let (s, l) = log(&changed(&dir, "edge.toml", &edits));
        assert_ne!(blown(&l).first(), Some(&"F1"));
        assert!(l.blows.first().map_or(true, |b| b.t_s > EDGE_S[0]));
        let bad = failed(&s, &l);
        assert!(
            bad.iter().any(|b| b.starts_with("F1 blows first")),
            "{bad:?}"
        );
    }

    #[test]
    fn c6_eight_fuses_at_one_and_a_half_times_the_rating_all_blow() {
        let (s, l) = log(&example("n8.toml"));
        assert_eq!(failed(&s, &l), Vec::<String>::new());
        assert_eq!(l.blows.len(), 8);
        // Mirror pairs melt in the same step, with the same time, lower number first.
        assert_eq!(blown(&l), ["F4", "F5", "F3", "F6", "F2", "F7", "F1", "F8"]);
        for pair in l.blows.chunks(2) {
            assert_eq!(pair[0].t_s, pair[1].t_s);
        }
    }
}

/// Times to blow of `edge` on Linux (2026-12-30), s. Every system must be within 1 % (R7, eval C9).
const EDGE_S: [f64; 10] = [
    4.6434, 4.6588, 4.6719, 4.6813, 4.6874, 4.6909, 4.6927, 4.6934, 4.6937, 4.6937,
];

mod speed_slow {
    use super::*;

    #[test]
    fn c1_centred_screw_with_200_a_blows_nothing() {
        let (s, l) = log(&example("sym.toml"));
        assert_eq!(failed(&s, &l), Vec::<String>::new());
        assert_eq!(blown(&l), Vec::<&str>::new());
        assert_eq!(l.rows.last().expect("rows").t_s, 600.0);
        for i in l.rows.iter().flat_map(|r| &r.current_a) {
            assert!((i / 20.0 - 1.0).abs() < 0.01, "{i} A");
        }
    }

    #[test]
    fn c2_c5_c9_edge_cascade_starts_at_the_screw() {
        let start = Instant::now();
        let (s, l) = log(&example("edge.toml"));
        in_time(start.elapsed(), LIMIT).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(failed(&s, &l), Vec::<String>::new());
        assert_eq!(blown(&l)[..2], ["F1", "F2"]);
        assert_eq!(l.blows.len(), 10);
        for (b, reference) in l.blows.iter().zip(EDGE_S) {
            assert!((b.t_s / reference - 1.0).abs() < 0.01, "{b:?} {reference}");
        }
        // The state right after every blow but the last one, from the log itself.
        let mut seen = 0;
        for r in l.rows.iter().filter(|r| r.blown.contains(&true)) {
            let sum: f64 = r.current_a.iter().sum();
            assert!((sum / 300.0 - 1.0).abs() < 1e-3, "{sum} A");
            for (i, _) in r.current_a.iter().zip(&r.blown).filter(|c| *c.1) {
                assert!(i.abs() < 1e-6, "{i} A");
            }
            seen = seen.max(r.blown.iter().filter(|b| **b).count());
        }
        assert_eq!(seen, 9);
    }

    #[test]
    fn c7_eight_fuses_below_the_rating_stay() {
        let dir = Dir::new("scenario_c7");
        let edits = [("300.0", "180.0"), ("\"all\"", "\"none\"")];
        let (s, l) = log(&changed(&dir, "n8.toml", &edits));
        assert_eq!(failed(&s, &l), Vec::<String>::new());
        assert_eq!(l.rows.last().expect("rows").t_s, 600.0);
    }
}
