// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Fuse parts in the simulation (LoHuWiKa#038): `cNN` is check CNN of the ticket. The windows
//! come from the part files, `libcheck/fuse` checks their tables.

use crate::part_file;
use crate::support;

use std::fs;

use lohuwika_libformat::diag::Diagnostics;
use lohuwika_libformat::part::{check_part_file, PartInfo};
use part_file::{close, last, refused, run, FewParts};
use support::{cli, Run, Scratch, Table, ROOT};

/// Part files of all fuses.
fn fuses() -> Vec<PartInfo> {
    let folder = format!("{ROOT}/library/parts/protection");
    let files = fs::read_dir(folder).expect("folder").flatten();
    let mut diags = Diagnostics::new();
    let read = |e: fs::DirEntry| check_part_file(&e.path().to_string_lossy(), "part", &mut diags);
    let parts: Vec<PartInfo> = files.map(read).collect();
    assert_eq!((parts.len(), diags.errors()), (16, 0));
    parts
}

/// `amps` from 1 ms on through the fuse XF1 to ground, until `stop`.
fn step(part: &str, amps: f64, stop: f64, extra: &str) -> String {
    format!(
        "I1 0 a PULSE(0 {amps} 1m 1u 1u 1e7 2e7)\nXF1 a 0 {part}\nR1 a 0 1meg\n{extra}\n\
         .tran {} {stop}",
        stop / 100.0
    )
}

/// Time from the current step to the event; `None`: no line of a blown fuse.
fn blew(r: &Run) -> Option<f64> {
    assert_eq!(r.code, 0, "{}", r.err);
    if r.err.is_empty() {
        return None;
    }
    let rest = r
        .err
        .strip_prefix("fuse F1 blew at t = ")
        .expect("only this line");
    let t: f64 = rest.split(' ').next()?.parse().expect("time");
    Some(t - 1e-3)
}

const F25: &str = "generic_fuse_blade_regular rating_a=25";

#[test]
fn c6_c8_short_circuit_blows_with_a_line_and_opens() {
    let r = run(&step(F25, 87.5, 0.6, ""));
    let t = blew(&r).expect("blows");
    assert!((0.08..=0.5).contains(&t), "{t}");
    assert!(
        r.err.ends_with(" s, I = 87.5 A, T_element = 419.5 °C\n"),
        "{}",
        r.err
    );
    assert_eq!(r.err.lines().count(), 1);

    // A 9 V source: the current stops.
    let body = format!("V1 s 0 PULSE(0 9 1m 1u 1u 10 20)\nR1 s a 0.1\nXF1 a 0 {F25}\n.tran 1m 0.5");
    let r = run(&body);
    assert!(blew(&r).is_some());
    let t = Table::parse(&r.out);
    let amps = last(&t, "s(xf1.current)").abs();
    assert!(amps < 1e-8, "{amps}");
    close(9.0 / amps, 1e9, 1e-3);
}

#[test]
fn c7_c10_a_hot_fuse_blows_earlier() {
    let time = |ambient: &str| {
        let r = run(&step(F25, 33.75, 60.0, ambient));
        let table = Table::parse(&r.out);
        (
            blew(&r).expect("blows"),
            table.col("s(xf1.temp_element)")[0],
        )
    };
    let [cold, room, hot] = [
        ".stim XF1 t_ambient constant -40",
        "",
        ".stim XF1 t_ambient constant 85",
    ]
    .map(time);
    assert!(
        cold.0 > room.0 && room.0 > hot.0,
        "{cold:?} {room:?} {hot:?}"
    );
    for (start, want) in [(cold.1, -40.0), (room.1, 25.0), (hot.1, 85.0)] {
        assert!((start - want).abs() < 1e-6, "{start}, not {want}");
    }
}

#[test]
fn c11_a_blown_fuse_stays_open() {
    let body = format!(
        "I1 0 a PWL(0 0 1m 0 1.1m 87.5 0.5 87.5 0.51 0 20 0 20.01 10)\nXF1 a 0 {F25}\n\
         R1 a 0 1\n.tran 10m 21"
    );
    let r = run(&body);
    assert!(blew(&r).is_some());
    assert_eq!(r.err.lines().count(), 1, "{}", r.err);
    let t = Table::parse(&r.out);
    let after: Vec<usize> = (0..t.col("time").len())
        .filter(|&k| t.col("time")[k] > 0.4)
        .collect();
    assert!(after.iter().all(|&k| t.col("s(xf1.blown)")[k] == 1.0));
    // 10 A again: all of it in the resistor.
    close(last(&t, "v(a)"), 10.0, 1e-6);
    close(last(&t, "v(a)") / last(&t, "s(xf1.current)"), 1e9, 1e-3);
}

#[test]
fn c2_c9_wrong_ratings_are_refused() {
    let with = |rating: &str| {
        step(
            &format!("generic_fuse_blade_regular rating_a={rating}"),
            1.0,
            1.0,
            "",
        )
    };
    let text = "error[E0920]: rating 23 A not available for 'generic_fuse_blade_regular'; \
                allowed: 1, 2, 3, 4, 5, 7.5, 10, 15, 20, 25, 30, 35, 40";
    refused(&with("23"), 3, text);
    for rating in ["0", "-5"] {
        refused(&with(rating), 3, "error[E0922]: rating must be > 0");
    }
    let text =
        "error[E0050]: parameter 'r_cold' of part 'generic_fuse_blade_regular' is not adjustable";
    refused(
        &step("generic_fuse_blade_regular r_cold=1", 1.0, 1.0, ""),
        3,
        text,
    );
}

/// A fuse in a subcircuit, and two fuses: the smaller one blows first.
#[test]
fn references_and_order_of_the_lines() {
    let body = ".subckt box a b\nXF2 a b generic_fuse_blade_mini rating_a=5\n.ends\n\
                I1 0 a PULSE(0 40 1m 1u 1u 10 20)\nR1 a 0 1\nX3 a b box\n\
                XF1 b 0 generic_fuse_blade_mini rating_a=10\n.tran 1m 1";
    let r = run(body);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.starts_with("fuse X3.F2 blew at t = "), "{}", r.err);
    assert_eq!(
        r.err.lines().count(),
        1,
        "F1 has no current any more: {}",
        r.err
    );
}

/// `--step` runs have the line too.
#[test]
fn every_run_of_a_sweep_has_its_line() {
    let body = format!(
        ".param i=30\n.step param i list 25 87.5\n{}",
        step(F25, 1.0, 0.6, "")
    );
    let body = body.replace("PULSE(0 1 1m", "PULSE(0 {i} 1m");
    let r = run(&body);
    assert_eq!(r.code, 0, "{}", r.err);
    let lines = r.err.lines().filter(|l| l.contains("fuse F1 blew at t = "));
    assert_eq!(lines.count(), 1, "{}", r.err);
}

/// The example of the documentation runs and blows its fuse.
#[test]
fn the_documented_example_runs() {
    let page = fs::read_to_string(format!("{ROOT}/docs/parts/fuses.md")).expect("page");
    let page = page.replace("\r\n", "\n");
    let example = page.split("```spice\n").nth(1).expect("example");
    let r = run(example.split("```").next().expect("end"));
    let t = blew(&r).expect("blows");
    // The short circuit starts at 100 ms.
    assert!(t > 0.099 && t < 0.2, "{t}");
}

mod speed_medium {
    use super::*;

    /// The smallest, the default and the largest rating of every part at every point of its curve.
    #[test]
    fn c3_every_part_blows_inside_its_windows() {
        let parts = fuses();
        let check = |p: &PartInfo| {
            let fuse = p.fuse.as_ref().expect("[fuse]");
            let n = fuse.ratings.len();
            let library = FewParts::new(&[&format!("protection/{}.toml", p.id)]);
            let mut points = 0;
            for e in [0, n / 2, n - 1].map(|k| fuse.ratings[k]) {
                for point in fuse.curve.iter().filter(|c| c.applies(e.rating_a)) {
                    let part = format!("{} rating_a={}", p.id, e.rating_a);
                    let holds = point.t_max.is_infinite();
                    let stop = if holds { point.t_min } else { point.t_max } * 1.01 + 1e-3;
                    let body = step(&part, point.multiple * e.rating_a, stop, "");
                    let found = blew(&library.run(&body));
                    let at = format!("{part} at {} times: {found:?}", point.multiple);
                    match found {
                        None => assert!(holds, "{at}"),
                        Some(t) => {
                            // 1 us rise of the current, 6 digits of the line.
                            let room = 2e-6 + t * 1e-4;
                            assert!(t >= point.t_min - room && t <= point.t_max + room, "{at}");
                            close(t, e.t_blow(point.multiple, 25.0), 0.02);
                        }
                    }
                    points += 1;
                }
            }
            points
        };
        let total: usize = std::thread::scope(|s| {
            let half = parts.len() / 2;
            let work = [&parts[..half], &parts[half..]];
            let work = work.map(|list| s.spawn(move || list.iter().map(check).sum::<usize>()));
            work.into_iter().map(|w| w.join().expect("windows")).sum()
        });
        assert!(total > 150, "{total} points");
    }

    #[test]
    fn c5_c11_rated_current_holds_for_an_hour() {
        let r = run(&step(F25, 25.0, 3600.0, ""));
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let t = Table::parse(&r.out);
        assert_eq!(last(&t, "s(xf1.blown)"), 0.0);
        // Far from the 1 GOhm of the open state, below the melting temperature.
        assert!(last(&t, "v(a)") / 25.0 < 0.01);
        assert!(last(&t, "s(xf1.temp_element)") < 419.5);
    }

    /// R4: the temperature of a pad from `lohuwika layout thermal --csv` is the ambient of the fuse.
    #[test]
    fn the_board_temperature_heats_the_fuse() {
        let mut s = Scratch::new();
        let board = format!("{ROOT}/crates/lohuwika-layout/tests/fixtures/fan_asym.kicad_pcb");
        let board = s.write("fan.kicad_pcb", &fs::read_to_string(board).expect("board"));
        let config = "[thermal]\ndt = 10.0\n[[heat_source]]\nref = \"J3\"\npower_w = 1.0\n";
        s.write("lohuwika-layout.toml", config);
        let csv = s.path("heat.csv").to_string_lossy().into_owned();
        let r = cli(&["layout", "thermal", &board, "--t-end", "300", "--csv", &csv]);
        assert_eq!(r.code, 0, "{}", r.err);

        let simulate = |s: &mut Scratch, stim: &str| {
            let body = step(F25, 25.0, 300.0, stim);
            let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
            cli(&["run", "--library", &format!("{ROOT}/library"), &path])
        };
        let r = simulate(&mut s, ".stim XF1 t_ambient pwl file=heat.csv col=T(J3)");
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let t = Table::parse(&r.out);
        let heat = Table::parse(&fs::read_to_string(&csv).expect("csv").replace("F.Cu", "0"));
        close(last(&t, "s(xf1.t_ambient)"), last(&heat, "T(J3)"), 1e-6);
        assert!(last(&t, "s(xf1.t_ambient)") > 40.0);

        let r = simulate(&mut s, ".stim XF1 t_ambient pwl file=heat.csv col=T(F9)");
        assert_eq!(r.code, 1);
        let want = "error[E0273]";
        assert!(
            r.err.contains(want) && r.err.contains("no column 'T(F9)'"),
            "{}",
            r.err
        );
    }
}

/// LoHuWiKa#371 C3, C4: a table of `layout thermal --csv` with a comma in a pad number.
#[test]
fn t371_comma_in_a_pad_number() {
    let mut s = Scratch::new();
    let mut simulate = |table: &str, column: &str| {
        s.write("heat.csv", table);
        let stim = format!(".stim XF1 t_ambient pwl file=heat.csv col={column}");
        let body = step(F25, 25.0, 10.0, &stim);
        let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
        cli(&["run", "--library", &format!("{ROOT}/library"), &path])
    };
    let table = "t_s,max_c,\"T(U1.1,2)\",T(U1)\n0,90,25,25\n10,90,45,35\ninf,90,80,80\n";
    for (column, want) in [("T(U1)", 35.0), ("\"T(U1.1,2)\"", 45.0)] {
        let r = simulate(table, column);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{column}");
        close(last(&Table::parse(&r.out), "s(xf1.t_ambient)"), want, 1e-6);
    }
    let r = simulate(&table.replace("45,35", "45,35,1"), "T(U1)");
    assert_eq!(r.code, 1);
    let want = "row 2 has 5 fields, header has 4";
    assert!(r.err.contains("E0262") && r.err.contains(want), "{}", r.err);
}
