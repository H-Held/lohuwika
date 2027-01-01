// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#031: `run --period-cache`; `cache031_cNN` is check CNN of the ticket.

use crate::support;

use lohuwika_core::pattern::{PatternReport, PatternSettings, PatternStatus};
use lohuwika_core::period_cache::{PeriodCacheCounts, PeriodCacheReport, PeriodCacheSettings};
use lohuwika_core::sim::circuit::{RowSink, Settings, ShootSettings};
use lohuwika_spice::import::{build_simulation, ImportOptions, Simulation};
use lohuwika_spice::netlist::{load_spice_file, FlattenOptions, ReadOptions};
use serde_json::{json, Value};
use support::{cli, Run, Scratch};

const NO_PATTERN: &str =
    "warning W0371: period cache: no recurring pattern, running without cache\n";
/// Limits of R6.
const REL: f64 = 1e-3;
const ABS: f64 = 1e-6;

fn data(name: &str) -> String {
    format!("{}/tests/data/steady/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn run(name: &str, args: &[&str]) -> Run {
    let path = data(name);
    cli(&[&["run", &path], args].concat())
}

/// `run` of `body` with a title line and `.end`.
fn run_text(body: &str, args: &[&str]) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    cli(&[&["run", &path], args].concat())
}

fn import(path: &str) -> Simulation {
    let flat = load_spice_file(path, &ReadOptions::default(), &FlattenOptions::default());
    let Ok(s) = build_simulation(&flat, &ImportOptions::default()) else {
        panic!("import of {path}");
    };
    s
}

/// The circuit `body` or a file of the test data, up to `stop`.
fn load(name: &str, stop: f64) -> Simulation {
    let mut s = import(&data(name));
    s.settings.stop = stop;
    s
}

fn load_text(body: &str) -> Simulation {
    let mut s = Scratch::new();
    import(&s.write("t.cir", &format!("test\n{body}\n.end\n")))
}

/// `slow_rc.cir` counts as settled with 3e-3 only.
fn settings(s: &Simulation, probe: &str, cache: Option<PeriodCacheSettings>) -> Settings {
    let rel_tol = if probe == "v(in)" { 3e-3 } else { 1e-3 };
    Settings {
        pattern: Some(PatternSettings {
            rel_tol,
            probe: Some(probe.to_owned()),
            ..PatternSettings::default()
        }),
        period_cache: cache,
        ..s.settings.clone()
    }
}

/// What a run gives.
struct Ran {
    pattern: PatternReport,
    cache: Option<PeriodCacheReport>,
    /// Accepted steps: the solver's work.
    steps: u64,
}

impl Ran {
    fn counts(&self) -> PeriodCacheCounts {
        self.cache.as_ref().expect("report of the cache").counts
    }
}

fn stream(
    s: &Simulation,
    probe: &str,
    cache: Option<PeriodCacheSettings>,
    sink: &mut dyn RowSink,
) -> Ran {
    let settings = settings(s, probe, cache);
    let ran = s.circuit.run_stream(&settings, &mut String::new(), sink);
    let result = ran.expect("run").result;
    Ran {
        pattern: *result.pattern.expect("pattern"),
        cache: result.period_cache.map(|c| *c),
        steps: result.accepted as u64,
    }
}

/// All rows.
#[derive(Default)]
struct All(Vec<Vec<f64>>);

impl RowSink for All {
    fn row(&mut self, row: &[f64]) {
        self.0.push(row.to_vec());
    }
    fn restart(&mut self) {
        self.0.clear();
    }
}

/// One wanted sample: so many seconds after the rising edge with this number; `None`: after 0.
type Place = (Option<usize>, f64);

/// Values at some places of a run, its rising edges and the peaks after each of them. It keeps no
/// rows.
struct Samples {
    /// Column of the probe and the level of its edges.
    probe: (usize, f64),
    /// In the order of the time.
    places: Vec<Place>,
    values: Vec<Vec<f64>>,
    edges: Vec<f64>,
    peaks: Vec<Vec<(f64, f64)>>,
    last: Vec<f64>,
    disorder: bool,
}

impl Samples {
    fn new(probe: (usize, f64), places: Vec<Place>) -> Self {
        Self {
            probe,
            places,
            values: Vec::new(),
            edges: Vec::new(),
            peaks: Vec::new(),
            last: Vec::new(),
            disorder: false,
        }
    }
}

impl RowSink for Samples {
    fn row(&mut self, row: &[f64]) {
        let (c, level) = self.probe;
        if !self.last.is_empty() {
            let last = &self.last;
            self.disorder |= row[0] <= last[0];
            let at = |t: f64| -> Vec<f64> {
                let part = (t - last[0]) / (row[0] - last[0]);
                let line = |(a, b): (&f64, &f64)| a + part * (b - a);
                last.iter().zip(row).map(line).collect()
            };
            if last[c] < level && row[c] >= level {
                let part = (level - last[c]) / (row[c] - last[c]);
                self.edges.push(last[0] + part * (row[0] - last[0]));
                self.peaks.push(row.iter().map(|&v| (v, v)).collect());
            }
            while let Some(&(edge, after)) = self.places.get(self.values.len()) {
                let start = match edge {
                    None => 0.0,
                    Some(k) => match self.edges.get(k) {
                        Some(&t) => t,
                        None => break,
                    },
                };
                if start + after > row[0] {
                    break;
                }
                self.values.push(at(start + after));
            }
        }
        if let Some(p) = self.peaks.last_mut() {
            for (p, &v) in p.iter_mut().zip(row) {
                *p = (p.0.min(v), p.1.max(v));
            }
        }
        self.last = row.to_vec();
    }
    fn restart(&mut self) {
        *self = Self::new(self.probe, std::mem::take(&mut self.places));
    }
}

/// The first sample outside of the limits of R6. The first column is the time.
fn compare(reference: &[Vec<f64>], got: &[Vec<f64>]) -> Result<(), String> {
    if reference.len() != got.len() {
        return Err(format!("{} samples, not {}", got.len(), reference.len()));
    }
    for (k, (a, b)) in reference.iter().zip(got).enumerate() {
        for c in 1..a.len() {
            let off = (a[c] - b[c]).abs();
            if off.is_nan() || off > REL * a[c].abs() + ABS {
                return Err(format!("sample {k}, column {c}: {} is not {}", b[c], a[c]));
            }
        }
    }
    Ok(())
}

/// The peaks of each period are equal within 2e-3.
fn compare_peaks(a: &Samples, b: &Samples) {
    // The last period is not whole.
    let count = a.peaks.len().min(b.peaks.len()) - 1;
    for k in 0..count {
        for (c, (a, b)) in a.peaks[k].iter().zip(&b.peaks[k]).enumerate().skip(1) {
            for (a, b) in [(a.0, b.0), (a.1, b.1)] {
                let limit = 2.0 * REL * a.abs() + ABS;
                assert!(
                    (a - b).abs() <= limit,
                    "period {k}, column {c}: {b}, not {a}"
                );
            }
        }
    }
}

/// 100 times over the run.
fn hundred(stop: f64) -> Vec<Place> {
    (0..100)
        .map(|k| (None, stop * (f64::from(k) + 0.6137) / 100.0))
        .collect()
}

fn usual() -> Option<PeriodCacheSettings> {
    Some(PeriodCacheSettings::default())
}

/// A state at the start of each period.
type States = Vec<Vec<f64>>;

/// Share of the periods that find an entry: a period whose start is within `q` tolerances of the
/// entry, or with `phi`, the change of the end per change of the start, a period whose end is
/// within that of the corrected end of the nearest entry.
fn hit_rate(states: &States, q: f64, phi: Option<f64>) -> f64 {
    let near = |a: &[f64], b: &[f64]| {
        let each = a.iter().zip(b);
        each.fold(0.0_f64, |m, (a, b)| {
            m.max((a - b).abs() / (ABS + REL * b.abs()))
        })
    };
    let mut entries: Vec<usize> = Vec::new();
    let mut hits = 0_u32;
    for (k, w) in states.windows(2).enumerate() {
        let best = entries
            .iter()
            .map(|&e| (near(&w[0], &states[e]), e))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let hit = best.is_some_and(|(off, e)| match phi {
            None => off <= q,
            Some(phi) => {
                let corrected: Vec<f64> = (0..w[0].len())
                    .map(|i| states[e + 1][i] + phi * (w[0][i] - states[e][i]))
                    .collect();
                near(&w[1], &corrected) <= q
            }
        });
        if hit {
            hits += 1;
        } else {
            entries.push(k);
        }
    }
    f64::from(hits) / (states.len() - 1) as f64
}

/// Values of the columns `columns` at the rising edges after `from`.
fn states_of(s: &Simulation, probe: (&str, usize, f64), columns: &[usize]) -> States {
    let (name, c, level) = probe;
    let mut rows = All::default();
    let ran = stream(s, name, None, &mut rows);
    let from = ran.pattern.settled_at_s.expect("settled");
    let mut found = States::new();
    for w in rows.0.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if a[0] > from && a[c] < level && b[c] >= level {
            let part = (level - a[c]) / (b[c] - a[c]);
            found.push(
                columns
                    .iter()
                    .map(|&k| a[k] + part * (b[k] - a[k]))
                    .collect(),
            );
        }
    }
    found
}

/// The study, R1. The states of both circuits are node voltages. `Phi`: exp(-T / RC) for the
/// low-pass; the edge of the astable forgets the period before it.
fn study(pwm: f64, astable: f64) {
    let phi = lohuwika_math::exp(-50e-6 / 220e-6);
    let slow = lohuwika_math::exp(-1e-3);
    println!("| circuit | q | without correction | with |");
    for (name, stop, probe, columns, phi) in [
        ("pwm_rc.cir", pwm, ("v(pwm)", 1, 1.65), vec![2], phi),
        (
            "astable.cir",
            astable,
            ("v(c1)", 2, 2.5),
            vec![2, 3, 4, 5],
            0.0,
        ),
        ("slow_rc.cir", 0.5, ("v(in)", 1, 0.5), vec![2], slow),
    ] {
        let states = states_of(&load(name, stop), probe, &columns);
        for q in [1.0, 3.0, 10.0] {
            let (without, with) = (hit_rate(&states, q, None), hit_rate(&states, q, Some(phi)));
            println!(
                "| {name} | {q} | {:.2} % | {:.2} % |",
                100.0 * without,
                100.0 * with
            );
            let enough = without >= 0.3 && with >= 0.3;
            assert!(
                enough || name == "slow_rc.cir",
                "{name} {q}: {without} {with}"
            );
        }
    }
}

#[test]
fn cache031_c01_study_of_the_hit_rate() {
    study(0.05, 0.5);
    // Negative: a state that never comes back.
    let never: States = (0..50).map(|k| vec![f64::from(k * k)]).collect();
    assert_eq!(hit_rate(&never, 10.0, None), 0.0);
}

#[test]
#[ignore = "study over the whole time, needs 1 GB: --release -- --ignored --nocapture"]
fn study_of_the_whole_runs() {
    study(1.0, 10.0);
}

/// A double scroll: never the same cycle again.
const CHAOS: &str = "C1 x 0 10n
C2 y 0 100n
L1 y 0 18m
R1 x y 1.6k
B1 x 0 I=-0.409m*V(x)-0.174m*(abs(V(x)+1)-abs(V(x)-1))
.ic v(x)=0.1 v(y)=0
.tran 1u 100m 0 1u UIC";

/// Without the cache and with it the same rows, and no period replayed. The messages of the cache.
fn unchanged(body: &str, probe: &str) -> String {
    let base = run_text(body, &["--steady", probe]);
    let r = run_text(body, &["--steady", probe, "--period-cache"]);
    assert_eq!((base.code, r.code), (0, 0), "{} {}", base.err, r.err);
    assert!(r.out == base.out && r.out.lines().count() > 100);
    let rest = r.err.strip_prefix(&base.err);
    rest.unwrap_or_else(|| panic!("{} {}", base.err, r.err))
        .to_owned()
}

fn off(why: &str) -> String {
    format!("warning W0372: period cache: {why}, running without cache\n")
}

#[test]
fn cache031_c02_chaos_runs_without_the_cache() {
    assert_eq!(unchanged(CHAOS, "v(x)"), NO_PATTERN);
    // Each cycle is as the one before, but a slow sine goes on.
    let two = "V1 a 0 PULSE(0 1 0 1u 1u 49u 100u)
R1 a out 1k
C1 out 0 100n
V2 b 0 SIN(0 300u 1.234)
R2 b out 1k
.tran 1u 50m 0 1u UIC";
    assert_eq!(
        unchanged(two, "v(a)"),
        off("a source does not repeat with the period")
    );
}

#[test]
fn cache031_c03_c08_c09_pwm_is_replayed() {
    let args = ["--period-cache", "--steady", "v(out)"];
    let mut s = Scratch::new();
    let body = std::fs::read_to_string(data("pwm_rc.cir")).expect("read");
    let path = s.write("t.cir", &body.replace(" 5m ", " 50m "));
    let r = cli(&[&["run", &path], &args[..]].concat());
    assert_eq!(r.code, 0, "{}", r.err);
    let (first, rest) = r.out.split_once('\n').expect("lines");
    let tail = r.err.lines().last().expect("message");
    let skipped: u64 = tail
        .strip_prefix("period cache: ")
        .and_then(|t| t.split(' ').next()?.parse().ok())
        .unwrap_or_else(|| panic!("{}", r.err));
    assert!(skipped > 800 && tail.ends_with(" 0 dropped"), "{tail}");
    // R4.
    assert!(first.starts_with("# cache: periods "), "{first}");
    assert!(first.contains(" replayed, except "), "{first}");
    assert!(rest.starts_with("time,v(pwm),v(out)"));
    // Until the first replayed period the rows keep their bits.
    let base = cli(&["run", &path, "--steady", "v(out)"]);
    let same = base
        .out
        .lines()
        .zip(rest.lines())
        .take_while(|(a, b)| a == b);
    assert!(same.count() > 1000);

    let sim = load("pwm_rc.cir", 0.05);
    let probe = (1, 1.65);
    let (mut a, mut b) = (Samples::new(probe, vec![]), Samples::new(probe, vec![]));
    stream(&sim, "v(out)", None, &mut a);
    let ran = stream(&sim, "v(out)", usual(), &mut b);
    assert!(ran.counts().hits > 0 && ran.counts().dropped == 0);
    assert_eq!(a.peaks.len(), 1000);
    assert_eq!(b.peaks.len(), a.peaks.len());
    assert!(!b.disorder);
    compare_peaks(&a, &b);
}

/// Exactly this usage error.
fn usage(args: &[&str], text: &str) {
    let r = run("pwm_rc.cir", args);
    let want = format!("lohuwika: {text}\nRun 'lohuwika --help' for usage.\n");
    assert_eq!((r.code, r.err, r.out.as_str()), (2, want, ""), "{args:?}");
}

#[test]
fn cache031_c04_needs_steady() {
    let text = "error E0370: --period-cache needs --steady <probe>";
    usage(&["--period-cache"], text);
}

const ON: [&str; 3] = ["--steady", "v(out)", "--period-cache"];

#[test]
fn cache031_c05_q_is_1_3_or_10() {
    for q in ["5", "0", "x", "1.0"] {
        let args = [&ON[..], &["--cache-q", q]].concat();
        usage(&args, "error E0371: --cache-q must be 1, 3 or 10");
    }
    for q in ["1", "3", "10"] {
        assert_eq!(
            run("pwm_rc.cir", &[&ON[..], &["--cache-q", q]].concat()).code,
            0
        );
    }
}

#[test]
fn cache031_c06_guard_is_a_share() {
    for g in ["0", "-0.1", "1.01", "nan", "x"] {
        let args = [&ON[..], &["--cache-guard", g]].concat();
        usage(&args, "error E0372: --cache-guard must be in (0, 1]");
    }
    let r = run("pwm_rc.cir", &[&ON[..], &["--cache-guard", "50m"]].concat());
    assert_eq!(r.code, 0);
}

#[test]
fn options_that_do_not_fit() {
    let more = |o: &[&'static str]| [&ON[..], o].concat();
    let not = |o: &str| format!("error: --period-cache cannot be used with {o}");
    usage(&more(&["--steady-stop"]), &not("--steady-stop"));
    usage(&more(&["--shoot", "50u"]), &not("--shoot"));
    usage(
        &more(&["--format", "bin", "-o", "x.bin"]),
        &not("--format bin"),
    );
    let steady = ["--steady", "v(out)"];
    let alone = |o: &[&'static str]| [&steady[..], o].concat();
    usage(
        &alone(&["--cache-q", "3"]),
        "error: --cache-q needs --period-cache",
    );
    usage(
        &alone(&["--cache-guard", "1"]),
        "error: --cache-guard needs --period-cache",
    );
}

/// The entry is moved by two tolerances; the first check finds it.
#[test]
fn cache031_c07_a_wrong_entry_is_dropped() {
    let sim = load("pwm_rc.cir", 0.05);
    let wrong = |by| {
        Some(PeriodCacheSettings {
            inject: Some(by),
            ..PeriodCacheSettings::default()
        })
    };
    let mut b = Samples::new((1, 1.65), hundred(0.05));
    let ran = stream(&sim, "v(pwm)", wrong(2.0), &mut b);
    let report = ran.cache.as_ref().expect("report");
    assert_eq!(report.counts.dropped, 1);
    assert!((report.deviations[0] - 2.0).abs() < 0.2, "{report:?}");
    // It learned again, and the result is right.
    assert!(ran.counts().skipped_periods > 700, "{report:?}");
    let mut a = Samples::new((1, 1.65), hundred(0.05));
    stream(&sim, "v(pwm)", None, &mut a);
    assert_eq!(compare(&a.values, &b.values), Ok(()));
    // Negative: half a tolerance is allowed.
    let ran = stream(&sim, "v(pwm)", wrong(0.5), &mut All::default());
    assert_eq!(ran.counts().dropped, 0);
}

#[test]
fn cache031_c10_c12_without_the_option_nothing_changes() {
    let plain = run("pwm_rc.cir", &[]);
    let r = run("pwm_rc.cir", &["--steady", "v(out)", "--progress=json"]);
    assert_eq!((plain.code, r.code), (0, 0));
    assert!(r.out == plain.out && r.out.starts_with("time,"));
    assert!(!r.out.contains("# cache") && !r.err.contains("period cache"));
    let off = json!({"enabled": false, "hits": 0, "misses": 0, "recomputed": 0, "dropped": 0});
    assert_eq!(done(&r)["patterns"]["cache"], off);
}

/// The last line of the progress.
fn done(r: &Run) -> Value {
    let line = r.err.lines().rfind(|l| l.starts_with('{'));
    let v: Value = serde_json::from_str(line.expect("line")).expect("JSON");
    assert_eq!(v["event"], "done");
    v
}

#[test]
fn cache031_c11_progress_has_the_counters() {
    for more in [&[][..], &["--record", "none"]] {
        let args = [&ON[..], &["--progress=json"], more].concat();
        let r = run("pwm_rc.cir", &args);
        assert_eq!(r.code, 0, "{}", r.err);
        let c = &done(&r)["patterns"]["cache"];
        assert_eq!(c["enabled"], true);
        let count = |k: &str| c[k].as_u64().unwrap_or_else(|| panic!("{k}: {c}"));
        assert!(count("skipped_periods") > 30, "{c}");
        assert_eq!(
            count("hits"),
            count("skipped_periods") + count("recomputed")
        );
        // Settled after 28 of the 100 periods.
        let all = count("hits") + count("misses");
        assert!((65..=73).contains(&all), "{c}");
    }
}

#[test]
fn cache031_c13_pwm_of_a_second() {
    let sim = load("pwm_rc.cir", 1.0);
    let mut a = Samples::new((1, 1.65), hundred(1.0));
    let full = stream(&sim, "v(pwm)", None, &mut a);
    for q in [1, 3, 10] {
        let set = PeriodCacheSettings {
            q,
            ..PeriodCacheSettings::default()
        };
        let mut b = Samples::new((1, 1.65), hundred(1.0));
        let ran = stream(&sim, "v(pwm)", Some(set), &mut b);
        assert_eq!(b.values.len(), 100);
        assert!(!b.disorder, "the time does not rise from row to row");
        assert_eq!(compare(&a.values, &b.values), Ok(()), "{q}");
        compare_peaks(&a, &b);
        // The time depends on the machine, the work does not.
        assert!(10 * ran.steps < full.steps, "{} {}", ran.steps, full.steps);
    }
}

/// What C14 compares: samples at the same offset from the matching rising edge.
struct Astable {
    /// The full run against its own next period: values above the limits of R6, largest share.
    own: (usize, f64),
    /// The cached run against the full run.
    cached: (usize, f64),
    full: Vec<Vec<f64>>,
    replayed: Vec<Vec<f64>>,
}

/// Values above the limits of R6 and the largest share of a limit.
fn misses(reference: &[Vec<f64>], got: &[Vec<f64>]) -> (usize, f64) {
    let mut found = (0, 0.0_f64);
    for (a, b) in reference.iter().zip(got) {
        for (a, b) in a.iter().zip(b).skip(1) {
            let share = (a - b).abs() / (REL * a.abs() + ABS);
            found = (found.0 + usize::from(share > 1.0), found.1.max(share));
        }
    }
    found
}

/// The three circuits of C14: as it is, another start, other values.
const ASTABLES: [(&str, &str); 3] = [
    ("", ""),
    (
        "v(c1)=0 v(b1)=0.7 v(b2)=-4 v(c2)=5",
        "v(c1)=5 v(b1)=-2.5 v(b2)=0.7 v(c2)=0",
    ),
    (
        "RB2 vcc b2 47k\nCA c1 b2 15n",
        "RB2 vcc b2 68k\nCA c1 b2 12n",
    ),
];

/// The full run and the cached one, both with the same settings. `step`: the largest time step.
fn astable(variant: usize, stop: f64, step: Option<f64>) -> Astable {
    let text = std::fs::read_to_string(data("astable.cir")).expect("read");
    let text = text.replace("\r\n", "\n");
    let (old, new) = ASTABLES[variant];
    assert!(text.contains(old));
    let mut s = Scratch::new();
    let mut sim = import(&s.write("t.cir", &text.replace(old, new)));
    if let Some(step) = step {
        sim.settings.max_step = step;
    }
    sim.settings.stop = 0.05;
    let short = stream(&sim, "v(c1)", None, &mut All::default());
    let period = short.pattern.period_s.expect("period");
    sim.settings.stop = stop;

    // Each place, and the same one a period later.
    let last = (stop / period) as usize - 4;
    let place = |k: u32| {
        let after = (f64::from(k * 37 % 100) + 0.37) / 100.0 * period;
        let edge = (2 * k as usize + 1) * last / 200;
        [(Some(edge), after), (Some(edge + 1), after)]
    };
    let places: Vec<Place> = (0..100).flat_map(place).collect();
    let probe = (2, 2.5);
    let mut a = Samples::new(probe, places.clone());
    let full = stream(&sim, "v(c1)", None, &mut a);
    let mut b = Samples::new(probe, places);
    let ran = stream(&sim, "v(c1)", usual(), &mut b);
    let report = ran.cache.as_ref().expect("report");
    assert!(!b.disorder, "the time does not rise from row to row");
    assert_eq!(report.counts.dropped, 0, "{report:?}");
    assert!(5 * ran.steps < full.steps, "{report:?}");
    assert_eq!((a.values.len(), b.values.len()), (200, 200));
    let each = |values: &[Vec<f64>], from: usize| -> Vec<Vec<f64>> {
        values.iter().skip(from).step_by(2).cloned().collect()
    };
    let (now, next, replayed) = (each(&a.values, 0), each(&a.values, 1), each(&b.values, 0));

    let lengths: Vec<f64> = a.edges[20..].windows(2).map(|w| w[1] - w[0]).collect();
    let count = lengths.len() as f64;
    let mean = lengths.iter().sum::<f64>() / count;
    let scatter = (lengths.iter().map(|l| (l - mean) * (l - mean)).sum::<f64>() / count).sqrt();
    let edges = a.edges.iter().zip(&b.edges);
    let phase = edges.fold(0.0_f64, |m, (a, b)| m.max((a - b).abs()));
    let told = report.phase_error_s.expect("phase error");
    let (own, cached) = (misses(&now, &next), misses(&now, &replayed));
    println!(
        "circuit {variant}, {stop} s, step {step:?}: period {mean:e} s, scatter {scatter:e} s, phase \
         error {phase:e} s, estimated {told:e} s; values of 600 above the limits, largest share: \
         full run against its next period {own:?}, cached run {cached:?}"
    );
    assert!(
        phase <= 0.01 * mean && told <= 0.01 * mean,
        "{phase} {told}"
    );
    assert!(a.edges.len().abs_diff(b.edges.len()) <= 1);
    Astable {
        own,
        cached,
        full: now,
        replayed,
    }
}

/// C14. With the default step the solver places each edge with a scatter of 4.6 ns, and the full
/// run misses the limits against its own next period: no valid reference. So both runs take
/// steps of at most 1 us (`--max-step 1u`).
fn cached_equals_full(variant: usize, stop: f64) {
    let r = astable(variant, stop, Some(1e-6));
    assert_eq!(
        r.own.0, 0,
        "the full run is no valid reference: {:?}",
        r.own
    );
    assert_eq!(compare(&r.full, &r.replayed), Ok(()));
    assert_eq!(r.cached.0, 0);
}

#[test]
#[ignore = "six runs of 30 s take minutes: --release -- --ignored --nocapture"]
fn cache031_c14_astable_of_30_seconds() {
    for variant in 0..ASTABLES.len() {
        cached_equals_full(variant, 30.0);
    }
}

#[test]
#[ignore = "six runs of 30 s take minutes: --release -- --ignored --nocapture"]
fn cache031_c14_default_step_of_30_seconds() {
    for variant in 0..ASTABLES.len() {
        astable(variant, 30.0, None);
    }
}

#[test]
fn cache031_c15_the_comparison_finds_one_wrong_sample() {
    let good: Vec<Vec<f64>> = (0..100).map(|k| vec![f64::from(k), 1.0, 2.0]).collect();
    assert_eq!(compare(&good, &good), Ok(()));
    let mut moved = good.clone();
    moved[42][2] += 2.0 * (REL * 2.0 + ABS);
    let text = compare(&good, &moved).expect_err("rejected");
    assert!(text.starts_with("sample 42, column 2: "), "{text}");
    assert_eq!(
        compare(&good, &good[1..]).expect_err("rejected"),
        "99 samples, not 100"
    );
}

#[test]
fn cache031_c16_no_pattern() {
    let base = run("dc.cir", &["--steady", "v(out)"]);
    let r = run("dc.cir", &ON);
    assert_eq!((r.code, &r.out), (0, &base.out));
    assert_eq!(r.err, format!("{}{NO_PATTERN}", base.err));
}

/// Neighbouring periods are equal within the tolerance, the steady state is far away: a cache
/// that only compares states would freeze the drift.
#[test]
fn a_slow_drift_is_not_frozen() {
    let sim = load("slow_rc.cir", 0.5);
    let (mut a, mut b) = (All::default(), All::default());
    stream(&sim, "v(in)", None, &mut a);
    for q in [1, 10] {
        let set = PeriodCacheSettings {
            q,
            ..PeriodCacheSettings::default()
        };
        let ran = stream(&sim, "v(in)", Some(set), &mut b);
        let report = ran.cache.expect("report");
        assert_eq!(ran.pattern.status, PatternStatus::Settled);
        assert_eq!(report.counts.skipped_periods, 0, "{report:?}");
        assert_eq!(report.off, Some("the periods still change"));
        assert!(a.0 == b.0);
        b.0.clear();
    }
}

/// A supply that steps in the middle of the run: the step is simulated, before and after it
/// periods are replayed.
#[test]
fn a_step_of_a_source_is_not_skipped() {
    let sim = load_text(
        "V1 a 0 PULSE(0 1 0 1u 1u 49u 100u)
R1 a out 1k
C1 out 0 100n
V2 b 0 PWL(0 0 50.03m 0 50.04m 3)
R2 b out 1k
.tran 1u 100m 0 1u UIC",
    );
    let (mut a, mut b) = (
        Samples::new((1, 0.5), hundred(0.1)),
        Samples::new((1, 0.5), hundred(0.1)),
    );
    stream(&sim, "v(a)", None, &mut a);
    let ran = stream(&sim, "v(a)", usual(), &mut b);
    let c = ran.counts();
    assert!(c.dropped == 0 && c.skipped_periods > 800, "{c:?}");
    assert_eq!(compare(&a.values, &b.values), Ok(()));
    compare_peaks(&a, &b);
    let before = &a.values[40];
    assert!((before[2] - a.values[90][2]).abs() > 1.0, "no step");
}

/// Only the general solver knows a delay.
const DELAYED: &str = "E1 late 0 a 0 laplace=exp(-s*10u)/(1+s*1u)\nR9 late 0 1k";

/// Reasons not to replay anything.
#[test]
fn circuits_without_the_cache() {
    let pwm = "V1 a 0 PULSE(0 1 0 1u 1u 49u 100u)\nR1 a out 1k\nC1 out 0 100n\n";
    let end = ".tran 1u 50m 0 1u UIC";
    // TC-364-3: Gear runs compiled now (LoHuWiKa#364 R4), without the cache.
    let gear = format!("{pwm}.options method=gear\n{end}");
    assert_eq!(unchanged(&gear, "v(a)"), off("method=gear has no cache"));
    let general = format!("{pwm}{DELAYED}\n{end}");
    let why = "the general solver runs this circuit";
    assert_eq!(unchanged(&general, "v(a)"), off(why));
    let timed = format!("{pwm}B1 b 0 V=1u*time\nR2 b out 1k\n{end}");
    let why = "a source is a formula of the time";
    assert_eq!(unchanged(&timed, "v(a)"), off(why));
    // A capacitor that nothing discharges holds any value.
    let free = format!("{pwm}C2 out f 1n\nC3 f 0 1n\n{end}");
    let why = "the circuit has no single steady state";
    assert_eq!(unchanged(&free, "v(a)"), off(why));
    let short = format!("{pwm}.tran 1u 2.4m 0 1u UIC");
    let why = "too few periods are left";
    assert_eq!(unchanged(&short, "v(a)"), off(why));
}

/// A triangle written as `PWL` has no period of its own, however often it repeats (LoHuWiKa#355).
/// The same triangle as `PULSE` is replayed.
#[test]
fn a_repeated_pwl_has_no_period() {
    let circuit = |source: &str| {
        format!("V1 a 0 {source}\nR1 a out 1k\nC1 out 0 100n\n.tran 1u 50m 0 1u UIC")
    };
    let mut corners = String::new();
    for k in 0..500 {
        corners += &format!("{}u 0 {}u 1 ", 100 * k, 100 * k + 50);
    }
    let pwl = circuit(&format!("PWL({corners}50m 0)"));
    let why = "no source has the detected period";
    assert_eq!(unchanged(&pwl, "v(a)"), off(why));
    let pulse = circuit("PULSE(0 1 0 50u 50u 0 100u)");
    let r = run_text(&pulse, &["--steady", "v(a)", "--period-cache"]);
    assert_eq!(r.code, 0);
    assert!(r.err.contains(" settled periods replayed, "), "{}", r.err);
}

/// Every period is a check: nothing is replayed, no bit changes.
#[test]
fn a_guard_of_1_replays_nothing() {
    let base = run("pwm_rc.cir", &["--steady", "v(out)"]);
    let r = run("pwm_rc.cir", &[&ON[..], &["--cache-guard", "1"]].concat());
    assert_eq!(r.code, 0);
    assert!(r.out == base.out);
    let text = "period cache: no period replayed\n";
    assert_eq!(r.err, format!("{}{text}", base.err));
}

/// Measurements read the replayed rows as well.
#[test]
fn measurements_see_the_replayed_periods() {
    let body = "V1 a 0 PULSE(0 1 0 1u 1u 49u 100u)
R1 a out 1k
C1 out 0 100n
.measure tran m AVG v(out) FROM=10m TO=50m
.check m min=0.4999 max=0.5001
.tran 1u 50m 0 1u UIC";
    for more in [&[][..], &["--record", "none"]] {
        let args = [&["--steady", "v(a)", "--period-cache"], more].concat();
        let r = run_text(body, &args);
        assert_eq!(r.code, 0, "{} {}", r.out, r.err);
        assert!(r.err.contains(" settled periods replayed, "), "{}", r.err);
    }
}

/// Settings of the library that the command line does not let through.
#[test]
fn settings_without_a_pattern_or_out_of_range() {
    let s = load("pwm_rc.cir", 1e-3);
    let error = |settings: &Settings| match s.circuit.run_table(settings) {
        Ok(_) => panic!("no error"),
        Err(e) => e.to_string(),
    };
    let mut wrong = settings(&s, "v(out)", usual());
    wrong.pattern = None;
    let text = "E0370: period cache needs a pattern to look for";
    assert!(error(&wrong).ends_with(text), "{}", error(&wrong));
    let q = PeriodCacheSettings {
        q: 2,
        ..PeriodCacheSettings::default()
    };
    let wrong = settings(&s, "v(out)", Some(q));
    let text = "period cache: invalid settings";
    assert!(error(&wrong).ends_with(text), "{}", error(&wrong));
}

/// LoHuWiKa#355: neither the command line nor the library takes fixed steps or a shooting with the
/// cache.
#[test]
fn fixed_steps_and_shooting_have_no_cache() {
    let fixed = [&ON[..], &["--fixed-step"]].concat();
    let text = "error: --period-cache cannot be used with --fixed-step";
    usage(&fixed, text);
    let s = load("pwm_rc.cir", 1e-3);
    let mut both = settings(&s, "v(out)", usual());
    assert!(s.circuit.run_table(&both).is_ok());
    both.shoot = Some(ShootSettings::new(5e-5));
    let Err(e) = s.circuit.run_table(&both) else {
        panic!("no error");
    };
    let text = "period cache: not with a shooting";
    assert!(e.to_string().ends_with(text), "{e}");
}

#[test]
fn the_page_explains_the_codes() {
    let (doc, dir) = support::repo_doc("docs/api/period-cache.md");
    for code in ["E0370", "E0371", "E0372", "W0370", "W0371", "W0372"] {
        assert!(doc.contains(&format!("**{code} explained:**")), "{code}");
    }
    assert_eq!(support::broken_links(&doc, &dir), Vec::<String>::new());
    let (progress, _) = support::repo_doc("docs/integration/PROGRESS_JSON.md");
    assert!(progress.contains("| `patterns.cache.skipped_periods` |"));
    let help = cli(&["--help"]).out;
    for option in ["--period-cache", "--cache-q", "--cache-guard"] {
        assert!(help.contains(option) && doc.contains(option), "{option}");
    }
}

/// LoHuWiKa#345: the option shows in every `progress` line, also when the general solver runs
/// the circuit and nothing is replayed.
#[test]
fn progress_lines_of_the_general_solver_know_the_option() {
    // TC-364-3: a delay instead of `method=gear`, which runs on the compiled solver now.
    let body = format!(
        "V1 a 0 PULSE(0 1 0 1u 1u 49u 100u)\nR1 a out 1k\nC1 out 0 100n\n{DELAYED}\n\
         .tran 1u 50m 0 1u UIC"
    );
    let lines = |more: &[&str]| {
        let every = ["--progress=json", "--progress-interval", "1u"];
        let r = run_text(&body, &[&["--steady", "v(a)"], &every[..], more].concat());
        assert_eq!(r.code, 0, "{}", r.err);
        let all = r.err.lines().filter(|l| l.starts_with('{'));
        let all = all.map(|l| serde_json::from_str(l).expect("JSON"));
        let lines: Vec<Value> = all.filter(|v: &Value| v["event"] != "start").collect();
        assert!(lines.len() > 2, "{}", r.err);
        lines
    };
    let zero = json!({"enabled": true, "hits": 0, "misses": 0, "recomputed": 0, "dropped": 0,
                      "skipped_periods": 0});
    for line in lines(&["--period-cache"]) {
        assert_eq!(line["patterns"]["cache"], zero, "{line}");
    }
    for line in lines(&[]) {
        assert_eq!(line["patterns"]["cache"]["enabled"], false, "{line}");
    }
}

mod speed_medium {
    use super::*;

    #[test]
    fn cache031_c14_astable() {
        cached_equals_full(0, 3.0);
    }

    #[test]
    fn cache031_c14_astable_with_another_start() {
        cached_equals_full(1, 3.0);
    }

    #[test]
    fn cache031_c14_astable_with_other_values() {
        cached_equals_full(2, 3.0);
    }

    /// Negative: with the default step the check of the reference finds that it is not valid. The
    /// phase stays within its limit. The numbers are in `docs/api/period-cache.md`.
    #[test]
    fn cache031_c14_the_default_step_gives_no_valid_reference() {
        let r = astable(0, 3.0, None);
        assert!(r.own.0 > 0, "{:?}", r.own);
    }

    /// The period fits the time steps, so rows of a replayed period meet the present row but for
    /// rounding, and late in the run two times can become one. The time must rise all the same.
    #[test]
    fn the_time_rises_from_row_to_row() {
        for (body, probe) in [
            (
                "V1 a 0 PULSE(0 1 0 1u 1u 49u 100u)\n\
                 R1 a out 1k\nC1 out 0 100n\n.tran 1u 20 0 1u UIC",
                "v(a)",
            ),
            (
                "V1 a 0 SIN(0 1 1k)\n\
                 R1 a out 1k\nC1 out 0 100n\n.tran 5u 50 0 5u UIC",
                "v(a)",
            ),
        ] {
            let mut b = Samples::new((1, 0.5), vec![]);
            let ran = stream(&load_text(body), probe, usual(), &mut b);
            assert!(ran.counts().skipped_periods > 10_000, "{:?}", ran.cache);
            assert!(!b.disorder, "{body}");
        }
    }
}
