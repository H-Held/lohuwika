// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Unit tests of `emi_cmd`.

use super::limit::Segment;
use super::*;

fn level(freq_hz: f64, average: f64) -> Level {
    Level {
        freq_hz,
        peak: average,
        quasi_peak: None,
        average,
    }
}

/// 60 dBuV average over the whole band.
fn flat() -> Limit {
    Limit {
        name: "flat".to_owned(),
        network: None,
        segments: vec![Segment {
            detector: Detector::Average,
            points: vec![(150e3, 60.0), (30e6, 60.0)],
        }],
    }
}

fn found(levels: &[Level]) -> Vec<(f64, f64)> {
    margins(levels, &[Detector::Average], &flat())
        .iter()
        .map(|m| (m.freq_hz, m.db()))
        .collect()
}

#[test]
fn margins_come_worst_first() {
    let got = found(&[level(1e6, 40.0), level(2e6, 70.0), level(3e6, 55.0)]);
    assert_eq!(got, [(2e6, -10.0), (3e6, 5.0), (1e6, 20.0)]);
}

#[test]
fn of_two_neighbours_closer_than_the_bandwidth_only_the_worst_stays() {
    assert_eq!(
        found(&[level(1e6, 40.0), level(1.008e6, 50.0)]),
        [(1.008e6, 10.0)]
    );
    // 9 kHz apart are two lines.
    assert_eq!(
        found(&[level(1e6, 40.0), level(1.009e6, 50.0)]),
        [(1.009e6, 10.0), (1e6, 20.0)]
    );
}

#[test]
fn ten_margins_per_detector_are_kept() {
    let levels: Vec<Level> = (0..12)
        .map(|k| level(1e6 + 1e5 * f64::from(k), 40.0 + f64::from(k)))
        .collect();
    let got = found(&levels);
    assert_eq!(got.len(), 10);
    // The two lowest levels are left out: the last margin is 60 - 42.
    assert_eq!(got[9].1, 18.0);
}

#[test]
fn the_verdict_follows_the_sign_of_the_worst_margin() {
    let of = |average| {
        let levels = [level(1e6, average)];
        let m = margins(&levels, &[Detector::Average], &flat());
        let v = verdict(Detector::Average, &levels, &m);
        (v.name(), v.margin())
    };
    // On the limit passes.
    assert_eq!(of(60.0), ("PASS", Some(0.0)));
    assert_eq!(of(60.5), ("FAIL", Some(-0.5)));
}

#[test]
fn without_a_limit_or_a_value_there_is_no_pass() {
    let levels = [level(1e6, 40.0)];
    assert_eq!(verdict(Detector::Peak, &levels, &[]).name(), "no limit");
    let got = verdict(Detector::QuasiPeak, &levels, &[]);
    assert_eq!((got.name(), got.margin()), ("not available", None));
}

#[test]
fn chosen_detectors_keep_one_order_and_appear_once() {
    let line: Vec<String> = ["r", "--probe", "a", "--detector", "avg,peak,avg"]
        .map(str::to_owned)
        .to_vec();
    let o = parse(&line).ok().expect("valid");
    assert_eq!(o.detectors, [Detector::Peak, Detector::Average]);
}

fn column(probe: &str, parts: &[&[u8]]) -> (Vec<(f64, f64)>, Option<String>) {
    let mut c = Column::new(probe);
    for p in parts {
        if c.write_all(p).is_err() {
            break;
        }
    }
    let _ = c.flush();
    let wrong = c.wrong.map(|w| match w {
        Wrong::NoTable(what) => what,
        Wrong::NoNode => "no node".to_owned(),
    });
    (c.points, wrong)
}

#[test]
fn a_table_in_pieces_is_read_line_by_line() {
    let parts: [&[u8]; 3] = [b"# shoot\nTime,V(Out),v(b)\n0,1", b",9\n\n1,2,", b"9"];
    let want = vec![(0.0, 1.0), (1.0, 2.0)];
    assert_eq!(column("OUT", &parts), (want.clone(), None));
    assert_eq!(column("v(out)", &parts), (want, None));
}

#[test]
fn a_table_that_is_wrong_says_where() {
    for (text, want) in [
        (&b"f,v(a)\n"[..], "line 1: the first column is not 'time'"),
        (b"time,v(b)\n", "no node"),
        (b"time,v(a)\n\xff\n", "line 2: no text"),
        (b"time,v(a)\n0,inf\n", "line 2: no finite number"),
    ] {
        assert_eq!(column("a", &[text]).1.as_deref(), Some(want));
    }
}

#[test]
fn equal_times_are_a_step_and_are_kept() {
    let got = column("a", &[b"time,v(a)\n1,0\n1,5\n"]);
    assert_eq!(got, (vec![(1.0, 0.0), (1.0, 5.0)], None));
}
