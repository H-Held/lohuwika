// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --progress=json` (LoHuWiKa#019): JSON lines about a running simulation on
//! standard error. Schema: `docs/integration/PROGRESS_JSON.md`.

use std::cell::RefCell;
use std::io::{self, Write};
use std::time::Instant;

use lohuwika_core::pattern::{PatternReport, PatternStatus};
use lohuwika_core::period_cache::PeriodCacheCounts;
use lohuwika_core::sim::circuit::{Circuit, RowSink, SimResult, Step};
use lohuwika_spice::expr::parse_spice_number;
use serde_json::{json, Value};

use crate::{report, usage_error, EXIT_CHECK, EXIT_OK};

/// Version of the lines; rises on a breaking change only.
const SCHEMA: u32 = 1;
/// Wall time between two lines, s.
const EVERY: f64 = 0.5;
/// No estimate of the remaining time before this share of the run and this wall time in s.
const ETA_FROM: (f64, f64) = (0.01, 1.0);
/// The estimate is `good` from this share on: measured within -12 % and +16 % for 80 % of 25
/// long circuits.
const ETA_GOOD: f64 = 0.2;
/// Most steps between two looks at the clock: a look costs as much as 1 % of a small step.
const MOST_STEPS: u32 = 256;

/// The options as given.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Options {
    /// `--progress`: whether `json`.
    json: Option<bool>,
    every: Option<f64>,
}

impl Options {
    /// Take the option `arg`, `next` is the next argument. Returns whether `next` was used, or
    /// the exit code after the message; `None`: not an option of this module.
    pub(crate) fn option(
        &mut self,
        arg: &str,
        next: Option<&String>,
        err: &mut dyn Write,
    ) -> Option<Result<bool, i32>> {
        let (name, own) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (arg, None),
        };
        let value = own.or(next.map(String::as_str));
        let bad = match name {
            "--progress" => match value {
                Some("json") => {
                    self.json = Some(true);
                    None
                }
                Some("none") => {
                    self.json = Some(false);
                    None
                }
                Some(m) => {
                    let text = format!("--progress: unknown mode '{m}' (use none or json)");
                    Some(report::usage_code(err, "E0340", &text))
                }
                None => Some(usage_error(err, "option --progress needs none or json")),
            },
            "--progress-interval" => match value.and_then(parse_spice_number) {
                Some(s) if s > 0.0 && s.is_finite() => {
                    self.every = Some(s);
                    None
                }
                Some(_) => {
                    let text = "--progress-interval must be > 0";
                    Some(report::usage_code(err, "E0341", text))
                }
                None => Some(usage_error(
                    err,
                    "option --progress-interval needs a time in seconds",
                )),
            },
            _ => return None,
        };
        Some(bad.map_or(Ok(own.is_none()), Err))
    }

    /// `--progress=json` was given.
    pub(crate) fn on(&self) -> bool {
        self.json == Some(true)
    }

    /// `--progress-interval` without `--progress`.
    pub(crate) fn check(&self) -> Result<(), &'static str> {
        if self.every.is_some() && self.json.is_none() {
            return Err("option --progress-interval needs --progress=json");
        }
        Ok(())
    }

    /// The writer of the lines, if asked for.
    pub(crate) fn meter<'a>(&self, out: impl Write + 'a, began: Instant) -> Option<Meter<'a>> {
        self.on()
            .then(|| Meter::new(Box::new(out), began, self.every.unwrap_or(EVERY)))
    }
}

/// Standard error for the messages and for the progress lines, which go on during the run and
/// are no part of the messages in a report.
pub(crate) struct Shared<'a>(RefCell<&'a mut dyn Write>);

impl<'a> Shared<'a> {
    pub(crate) fn new(err: &'a mut dyn Write) -> Self {
        Self(RefCell::new(err))
    }
}

impl Write for &Shared<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.borrow_mut().flush()
    }
}

/// Follows one run and writes its lines. It only reads: no value and no step depends on it.
pub(crate) struct Meter<'a> {
    out: Box<dyn Write + 'a>,
    began: Instant,
    every: f64,
    /// Wall time of the next line and of the last look at the clock, s.
    next: f64,
    looked: f64,
    /// Steps between two looks at the clock, and those left until the next one.
    skip: u32,
    left: u32,
    started: bool,
    /// Nobody reads the lines any more.
    closed: bool,
    /// End of the simulated time; `None`: no transient run.
    stop: Option<f64>,
    /// Largest time so far: a run that starts again does not go back.
    time: f64,
    /// Accepted and rejected steps and Newton iterations: of the attempts given up, and of
    /// this one.
    before: [u64; 3],
    now: [u64; 3],
    stepped: bool,
    /// `--steady auto`: the signal is not known at the start.
    auto: bool,
    patterns: Value,
}

impl<'a> Meter<'a> {
    fn new(out: Box<dyn Write + 'a>, began: Instant, every: f64) -> Self {
        Self {
            out,
            began,
            every,
            next: every,
            looked: 0.0,
            skip: 0,
            left: 0,
            started: false,
            closed: false,
            stop: None,
            time: 0.0,
            before: [0; 3],
            now: [0; 3],
            stepped: false,
            auto: false,
            patterns: patterns("off", None, None),
        }
    }

    fn wall(&self) -> f64 {
        self.began.elapsed().as_secs_f64()
    }

    /// The first line. `stop`: end of the transient run; `probe`: value of `--steady`, `None`
    /// inside for `auto`.
    pub(crate) fn start(
        &mut self,
        circuit: &Circuit,
        stop: Option<f64>,
        probe: Option<Option<&str>>,
    ) {
        self.stop = stop;
        if let Some(probe) = probe {
            self.auto = probe.is_none();
            self.patterns = patterns("searching", None, None);
            self.patterns["probe"] = json!(probe);
        }
        self.first(
            Some(circuit.node_names().len() - 1),
            Some(circuit.device_count()),
        );
    }

    fn first(&mut self, nodes: Option<usize>, elements: Option<usize>) {
        self.started = true;
        let wall = self.wall();
        self.next = wall + self.every;
        self.looked = wall;
        let mut line = self.line("start", wall);
        line["version"] = lohuwika_core::version::version().into();
        line["nodes"] = json!(nodes);
        line["elements"] = json!(elements);
        self.write(&line);
    }

    /// The fields of every line.
    fn line(&self, event: &str, wall: f64) -> Value {
        let fraction = self.stop.filter(|s| *s > 0.0).map(|stop| {
            // The solver ends within 1e-14 s of the stop time.
            if stop - self.time <= 1e-14 {
                1.0
            } else {
                (self.time / stop).clamp(0.0, 1.0)
            }
        });
        let known = fraction.filter(|f| {
            let (share, seconds) = ETA_FROM;
            event == "progress" && *f >= share && wall >= seconds
        });
        let total = |k: usize| self.before[k] + self.now[k];
        json!({
            "schema": SCHEMA,
            "event": event,
            "wall_s": wall,
            "t": self.stop.map(|_| self.time),
            "t_stop": self.stop,
            "fraction": fraction,
            "steps": total(0),
            "rejected": total(1),
            "newton_iters": total(2),
            "eta_s": known.map(|f| wall * (1.0 - f) / f),
            "eta_quality": known.map(|f| if f < ETA_GOOD { "rough" } else { "good" }),
            "patterns": self.patterns,
        })
    }

    /// One write per line. A reader that is gone does not stop the run.
    fn write(&mut self, line: &Value) {
        if self.closed {
            return;
        }
        let text = format!("{line}\n");
        let written = self.out.write_all(text.as_bytes());
        self.closed = written.and_then(|()| self.out.flush()).is_err();
    }

    /// The simulation gave `result`: its counters and pattern are the final ones.
    pub(crate) fn finished(&mut self, result: &SimResult) {
        self.now = [result.accepted, result.rejected, result.newton_iterations].map(u64::from);
        if !self.stepped {
            // A stored result, or a run with firmware or power states.
            let last = result.samples.last().map(|s| s.time);
            self.time = last.or(self.stop).unwrap_or(0.0);
        }
        if let Some(r) = &result.pattern {
            let status = match r.status {
                PatternStatus::Settled => "settled",
                PatternStatus::NotSettled => "not_settled",
                PatternStatus::NoPattern => "no_pattern",
            };
            let counts = result.period_cache.as_ref().map(|c| c.counts);
            self.patterns = patterns(status, Some(r), counts);
        }
    }

    /// The last line: the command ends with `code`; `error`: code and text of its first error.
    pub(crate) fn done(mut self, code: i32, error: Option<&(String, String)>) {
        if !self.started {
            self.first(None, None);
        }
        // A failed check or limit is a result of a complete run.
        let ok = code == EXIT_OK || code == EXIT_CHECK;
        let error = error.filter(|_| code != EXIT_OK);
        let mut line = self.line("done", self.wall());
        line["status"] = if ok { "ok" } else { "error" }.into();
        line["exit_code"] = code.into();
        line["code"] = json!(error.map(|e| &e.0));
        line["message"] = json!(error.map(|e| &e.1));
        self.write(&line);
    }
}

/// The object `patterns`, with `patterns.cache` from `counts`.
fn patterns(
    status: &str,
    report: Option<&PatternReport>,
    counts: Option<PeriodCacheCounts>,
) -> Value {
    json!({
        "enabled": status != "off",
        "probe": report.map(|r| &r.probe),
        "status": status,
        "period_s": report.and_then(|r| r.period_s),
        "settled_at_s": report.and_then(|r| r.settled_at_s),
        "edges_seen": report.map_or(0, |r| r.edges_seen),
        "cycles_compared": report.map_or(0, |r| r.cycles_compared),
        "cache": cache(counts),
    })
}

/// The object `patterns.cache` (LoHuWiKa#031); `None`: no `--period-cache`, then as before it.
fn cache(counts: Option<PeriodCacheCounts>) -> Value {
    let c = counts.unwrap_or_default();
    let mut v = json!({
        "enabled": counts.is_some(),
        "hits": c.hits,
        "misses": c.misses,
        "recomputed": c.recomputed,
        "dropped": c.dropped,
    });
    if counts.is_some() {
        v["skipped_periods"] = c.skipped_periods.into();
    }
    v
}

impl RowSink for Meter<'_> {
    fn row(&mut self, _row: &[f64]) {}

    fn restart(&mut self) {
        for (all, now) in self.before.iter_mut().zip(&mut self.now) {
            *all += std::mem::take(now);
        }
    }

    fn step(&mut self, step: &Step<'_>) {
        self.stepped = true;
        self.time = self.time.max(step.time);
        self.now = [step.accepted, step.rejected, step.newton_iterations].map(u64::from);
        if self.left > 0 {
            self.left -= 1;
            return;
        }
        let wall = self.wall();
        // Fast steps: look less often, but still often enough for the interval.
        self.skip = if wall - self.looked < 0.02 * self.every {
            (2 * self.skip + 1).min(MOST_STEPS)
        } else {
            self.skip / 2
        };
        self.left = self.skip;
        self.looked = wall;
        if wall < self.next {
            return;
        }
        self.next = wall + self.every;
        if let Some(r) = step.pattern.map(|p| p.report()) {
            let status = match r.status {
                PatternStatus::Settled => "settled",
                PatternStatus::NotSettled => "not_settled",
                PatternStatus::NoPattern => "searching",
            };
            self.patterns = patterns(status, Some(&r), step.cache);
            if self.auto && r.status == PatternStatus::NoPattern {
                self.patterns["probe"] = Value::Null;
            }
        }
        let line = self.line("progress", wall);
        self.write(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Lines of a run with `stop` = 1 s that began `ago` s before; `f` moves it.
    fn written(ago: f64, every: f64, f: impl FnOnce(&mut Meter<'_>)) -> Vec<Value> {
        let mut out = Vec::new();
        let began = Instant::now()
            .checked_sub(Duration::from_secs_f64(ago))
            .expect("time");
        let mut m = Meter::new(Box::new(&mut out), began, every);
        m.start(&Circuit::new(), Some(1.0), None);
        f(&mut m);
        m.done(0, None);
        let text = String::from_utf8(out).expect("text");
        let parse = |l| serde_json::from_str(l).expect("JSON");
        text.lines().map(parse).collect()
    }

    /// As the solver after a step to `time`.
    fn at(m: &mut Meter<'_>, time: f64, count: u64) {
        m.stepped = true;
        m.time = m.time.max(time);
        m.now = [count, 1, 2 * count];
        let wall = m.wall();
        let line = m.line("progress", wall);
        m.write(&line);
    }

    /// `eta_s` needs 1 % of the run and 1 s, and is a rough one below 20 %.
    #[test]
    fn remaining_time_needs_a_part_of_the_run() {
        let lines = |ago| {
            written(ago, 1.0, |m| {
                for t in [0.009, 0.01, 0.19, 0.2, 0.75] {
                    at(m, t, 1);
                }
            })
        };
        for v in lines(0.0) {
            assert!(v["eta_s"].is_null() && v["eta_quality"].is_null(), "{v}");
        }
        let v = lines(6.0);
        let quality: Vec<Option<&str>> = v.iter().map(|v| v["eta_quality"].as_str()).collect();
        let (rough, good) = (Some("rough"), Some("good"));
        assert_eq!(quality, [None, None, rough, rough, good, good, None]);
        let eta = v[5]["eta_s"].as_f64().expect("number");
        assert!((2.0..2.5).contains(&eta), "{eta}");
    }

    /// A run that starts again keeps the time reached and adds its steps.
    #[test]
    fn a_restart_does_not_go_back() {
        let v = written(0.0, 1.0, |m| {
            at(m, 0.5, 100);
            m.restart();
            at(m, 0.1, 5);
            at(m, 0.6, 120);
        });
        let get = |key: &str| -> Vec<f64> { v.iter().filter_map(|v| v[key].as_f64()).collect() };
        assert_eq!(get("t"), [0.0, 0.5, 0.5, 0.6, 0.6]);
        assert_eq!(get("steps"), [0.0, 100.0, 105.0, 220.0, 220.0]);
        assert_eq!(get("rejected"), [0.0, 1.0, 2.0, 2.0, 2.0]);
    }

    /// Counts writes after the reader is gone.
    struct Gone(usize);

    impl Write for &mut Gone {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            self.0 += 1;
            Err(io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_gone_reader_gets_no_more_lines() {
        let mut gone = Gone(0);
        let mut m = Meter::new(Box::new(&mut gone), Instant::now(), 1.0);
        m.start(&Circuit::new(), Some(1.0), None);
        at(&mut m, 0.5, 1);
        m.done(0, None);
        assert_eq!(gone.0, 1);
    }
}
