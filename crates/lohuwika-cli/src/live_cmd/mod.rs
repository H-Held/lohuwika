// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika live <board>` (LoHuWiKa#113, `docs/api/live.md`): layout checks and a Monte Carlo
//! analysis after every change of the board, as JSON lines.
//!
//! One thread looks at the file, counts the states and writes all lines; a second one calculates.
//! So a line of an old state cannot slip through: the thread that starts a new state is the one
//! that drops what still comes for the old one ([`Session`]). Another source of changes than the
//! file only has to end in [`Session::begin`].

mod watch;
mod work;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lohuwika_layout::board;
use lohuwika_layout::config::{self, DEFAULT_NAME, OLD_DEFAULT_NAME};
use lohuwika_layout::json::J;
use lohuwika_layout::live::{configured, Checked, CHECKS};
use serde_json::{json, Value};

use crate::live::{Live, Target};
use crate::outputs::Files;
use crate::{interrupt, report, usage_error, EXIT_INPUT, EXIT_OK, EXIT_USAGE};
use watch::{Bytes, Changes, Disk, Event, Look};
use work::{Found, Job, Monte, Task, Wanted};

/// Time between two looks at the file. After a look the program waits at least [`LOOK_PART`] times
/// as long as the look took.
const LOOK: Duration = Duration::from_millis(20);
const LOOK_PART: u32 = 4;
/// Results that wait to be written.
const QUEUE: usize = 1024;

/// The states of the board: which one is the newest, what was sent for the ones before.
struct Session {
    rev: u64,
    /// Flag of the job of `rev`; `None`: nothing of it is wanted any more.
    running: Option<Arc<AtomicBool>>,
    /// All results of `rev` were sent.
    complete: bool,
    /// The last sent result of every check.
    sent: BTreeMap<&'static str, Checked>,
}

impl Session {
    /// State 0 with its job.
    fn new(bytes: Bytes) -> (Self, Job) {
        let mut s = Self {
            rev: 0,
            running: None,
            complete: false,
            sent: BTreeMap::new(),
        };
        let job = s.job(bytes);
        (s, job)
    }

    fn job(&mut self, bytes: Bytes) -> Job {
        let cancel = Arc::new(AtomicBool::new(false));
        self.running = Some(Arc::clone(&cancel));
        self.complete = false;
        Job {
            rev: self.rev,
            bytes,
            cancel,
        }
    }

    /// The next state; the job of the one before is cancelled.
    fn begin(&mut self, bytes: Bytes) -> Job {
        self.cancel();
        self.rev += 1;
        self.job(bytes)
    }

    /// The content of the newest state is back after a change was seen: there is nothing to do when
    /// its results are out, else it runs again as a new state.
    fn back(&mut self, bytes: Bytes) -> Option<Job> {
        (!self.complete).then(|| self.begin(bytes))
    }

    /// From here on nothing of the newest state is sent, also not what is on its way.
    fn cancel(&mut self) {
        if let Some(flag) = self.running.take() {
            flag.store(true, Ordering::Relaxed);
        }
    }

    /// The next state is a file that cannot be read: its line.
    fn unreadable(&mut self, why: &str) -> Value {
        self.cancel();
        self.rev += 1;
        self.no_board(why)
    }

    fn no_board(&self, why: &str) -> Value {
        json!({
            "kind": "error",
            "board_rev": self.rev,
            "code": "E1420",
            "text": "cannot read board after save",
            "reason": why,
        })
    }

    /// The line for a result of the state `rev`; `None`: it is out of date, or it is
    /// the end.
    fn take(&mut self, rev: u64, found: Found) -> Option<Value> {
        if rev != self.rev || self.running.is_none() {
            return None;
        }
        Some(match found {
            Found::Done => {
                self.complete = true;
                return None;
            }
            Found::NoBoard(why) => self.no_board(&why),
            Found::Line(mut line) => {
                line["board_rev"] = rev.into();
                line
            }
            Found::Check(name, new) => {
                let changed = self.sent.get(name).map(|old| new.changed(old));
                let line = json!({
                    "kind": "layout",
                    "board_rev": rev,
                    "check": name,
                    "summary": new.summary.to_value(),
                    "changed": J::Arr(changed.unwrap_or_default()).to_value(),
                    "findings": J::Arr(new.findings.clone()).to_value(),
                });
                self.sent.insert(name, new);
                line
            }
        })
    }
}

/// Names of `--checks`; the exit code after the message for an unknown one.
fn checks(list: &str, err: &mut dyn Write) -> Result<Vec<&'static str>, i32> {
    let mut wanted = Vec::new();
    for name in list.split(',').map(str::trim) {
        let Some(known) = CHECKS.iter().find(|c| **c == name) else {
            let _ = writeln!(err, "error E1421: unknown live check '{name}'");
            return Err(EXIT_USAGE);
        };
        if !wanted.contains(known) {
            wanted.push(*known);
        }
    }
    Ok(wanted)
}

/// Command line.
#[derive(Default)]
struct Options {
    board: String,
    target: Option<Target>,
    checks: Option<Vec<&'static str>>,
    config: Option<PathBuf>,
    netlist: Option<String>,
    mc: Option<usize>,
    seed: Option<u64>,
    jobs: Option<usize>,
    libraries: Vec<String>,
}

fn parse(args: &[String], err: &mut dyn Write) -> Result<Options, i32> {
    let mut o = Options::default();
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let a = a.as_str();
        if !a.starts_with('-') {
            if !o.board.is_empty() {
                return Err(usage_error(err, "more than one board given"));
            }
            a.clone_into(&mut o.board);
            continue;
        }
        let known = [
            "--live",
            "--checks",
            "--config",
            "--netlist",
            "--mc",
            "--seed",
            "--jobs",
            "--library",
        ];
        if !known.contains(&a) {
            return Err(usage_error(err, &format!("unknown option '{a}'")));
        }
        let value = args.next();
        if a == "--live" {
            o.target = Some(Target::parse(value, err)?);
            continue;
        }
        let Some(v) = value.filter(|v| !v.is_empty()) else {
            return Err(usage_error(err, &format!("option {a} needs a value")));
        };
        match a {
            "--checks" => o.checks = Some(checks(v, err)?),
            "--config" => o.config = Some(PathBuf::from(v)),
            "--netlist" => o.netlist = Some(v.clone()),
            "--library" => o.libraries.push(v.clone()),
            "--mc" => match v.parse() {
                Ok(n) if (1..=lohuwika_spice::netlist::MAX_MC_RUNS).contains(&n) => {
                    o.mc = Some(n);
                }
                _ => {
                    let text = "--mc needs 1 to 100000 runs";
                    return Err(report::usage_code(err, "E1061", text));
                }
            },
            "--seed" => match v.parse() {
                Ok(n) => o.seed = Some(n),
                Err(_) => {
                    let text = "--seed needs a whole number from 0 to 2^64 - 1";
                    return Err(usage_error(err, text));
                }
            },
            _ => match v.parse() {
                Ok(n) if n >= 1 => o.jobs = Some(n),
                _ => return Err(report::usage_code(err, "E1052", "--jobs needs 1 or more")),
            },
        }
    }
    if o.board.is_empty() {
        return Err(usage_error(err, "live needs a board file"));
    }
    if o.target.is_none() {
        return Err(usage_error(err, "live needs --live <target>"));
    }
    if o.netlist.is_some() != o.mc.is_some() {
        return Err(usage_error(err, "--netlist and --mc need each other"));
    }
    let given = [
        (o.seed.is_some(), "--seed"),
        (o.jobs.is_some(), "--jobs"),
        (!o.libraries.is_empty(), "--library"),
    ];
    if let Some((_, name)) = given.iter().find(|(g, _)| *g && o.mc.is_none()) {
        return Err(usage_error(
            err,
            &format!("{name} needs --netlist and --mc"),
        ));
    }
    Ok(o)
}

/// No output replaces an input: the board, its config, the netlist and what belongs to it.
fn clash(o: &Options) -> Option<String> {
    let file = match &o.target {
        Some(Target::File(path)) => path.as_str(),
        _ => "",
    };
    let names = [DEFAULT_NAME, OLD_DEFAULT_NAME];
    let mut files = Files::default()
        .output("--live", file)
        .input("the board", &o.board)
        .config(o.config.as_deref(), o.board.as_ref(), names);
    if let Some(netlist) = &o.netlist {
        files = files.netlist(netlist, &o.libraries);
    }
    files.clash()
}

pub(crate) fn live_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match start(args, out, err) {
        Ok(code) | Err(code) => code,
    }
}

/// Checks everything that can be checked before the first state, then watches.
fn start(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, i32> {
    let o = parse(args, err)?;
    if let Some(text) = clash(&o) {
        return Err(usage_error(err, &text));
    }
    let path = PathBuf::from(&o.board);
    let mut layout_error = |e: lohuwika_layout::LayoutError| {
        let _ = writeln!(err, "{e}");
        e.exit
    };
    let clock = Instant::now();
    let mut disk = Disk::new(&path);
    let first = match disk.look(clock.elapsed()) {
        Look::Board(bytes) => bytes,
        Look::Unreadable(why) => {
            let what = format!("cannot read board '{}': {why}", path.display());
            return Err(layout_error(lohuwika_layout::LayoutError::input(
                "E0700", what,
            )));
        }
    };
    let board = board::parse(&first, &path).map_err(&mut layout_error)?;
    let config = config::load(o.config.as_deref(), &path).map_err(&mut layout_error)?;
    config.check_names(&board).map_err(&mut layout_error)?;
    let monte = match (o.netlist, o.mc) {
        (Some(netlist), Some(runs)) => {
            let wanted = Wanted {
                netlist,
                libraries: o.libraries,
                runs,
                seed: o.seed,
                jobs: o.jobs,
            };
            Some(Monte::new(wanted, &config, err)?)
        }
        _ => None,
    };
    let task = Task {
        board: path,
        checks: o.checks.unwrap_or_else(|| configured(&config)),
        config,
        monte,
    };
    let Some(target) = o.target else {
        return Err(EXIT_USAGE);
    };
    let stop = interrupt::begin();
    let mut live = Live::open_board(&target, 0, out, err)?;
    let alive = watch(&task, first, disk, clock, stop, &mut live);
    // A reader that ends closes the standard output: the normal end of a pipe.
    if live.closed() {
        return Ok(EXIT_OK);
    }
    let lost = live.close(err);
    if !alive {
        let _ = writeln!(err, "lohuwika: error: the analysis has stopped");
    }
    Ok(if lost || !alive { EXIT_INPUT } else { EXIT_OK })
}

/// Until Ctrl+C or until the lines cannot be written any more. Returns `false` when the
/// calculating thread is gone.
fn watch(
    task: &Task,
    first: Bytes,
    mut disk: Disk,
    clock: Instant,
    stop: &AtomicBool,
    live: &mut Live<'_>,
) -> bool {
    let (jobs, todo) = channel::<Job>();
    let (send, results) = sync_channel::<(u64, Found)>(QUEUE);
    let mut changes = Changes::new(Arc::clone(&first));
    let (mut session, job) = Session::new(first);
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || {
            for job in todo {
                // Without a receiver the program ends, and the job is cancelled.
                task.run(&job, &mut |found| drop(send.send((job.rev, found))));
            }
        });
        let _ = jobs.send(job);
        let mut next = clock.elapsed();
        let alive = loop {
            if stop.load(Ordering::SeqCst) || live.failed() {
                break true;
            }
            let now = clock.elapsed();
            // Also between two of many results.
            if now >= next {
                match changes.see(|| clock.elapsed(), |now| disk.look(now)) {
                    Event::Nothing => {}
                    Event::Changed => session.cancel(),
                    Event::Settled(bytes) => drop(jobs.send(session.begin(bytes))),
                    Event::Back(bytes) => {
                        if let Some(job) = session.back(bytes) {
                            let _ = jobs.send(job);
                        }
                    }
                    Event::Failed(why) => live.line(&session.unreadable(&why)),
                }
                let took = clock.elapsed().saturating_sub(now);
                next = clock.elapsed() + LOOK.max(took * LOOK_PART);
            }
            match results.recv_timeout(next.saturating_sub(clock.elapsed())) {
                Ok((rev, found)) => {
                    if let Some(line) = session.take(rev, found) {
                        live.line(&line);
                    }
                }
                Err(RecvTimeoutError::Timeout) => live.look(),
                Err(RecvTimeoutError::Disconnected) => break false,
            }
        };
        // Both ends close, so the other thread cannot wait for anything.
        session.cancel();
        drop((jobs, results));
        worker.join().is_ok() && alive
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(run: u64) -> Found {
        Found::Line(json!({"kind": "mc_run", "run": run}))
    }

    fn checked(ic_mm: f64) -> Checked {
        let text = format!(
            "(kicad_pcb (version 20260206) (generator \"t\") (layers (0 \"F.Cu\" signal))\n\
             (footprint \"a\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"U1\")\n\
             (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net \"V\")))\n\
             (footprint \"b\" (layer \"F.Cu\") (at {ic_mm} 0) (property \"Reference\" \"U2\")\n\
             (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net \"V\"))))\n"
        );
        let board = board::parse(text.as_bytes(), "b".as_ref()).expect("board");
        lohuwika_layout::live::check(&board, &config::Config::none(), "crossings").expect("check")
    }

    fn changed(line: &Value) -> usize {
        line["changed"].as_array().expect("changed").len()
    }

    #[test]
    fn states_count_up_and_mark_every_line() {
        let (mut s, first) = Session::new(Arc::from([1]));
        assert_eq!(first.rev, 0);
        assert_eq!(s.take(0, line(1)).expect("line")["board_rev"], 0);
        let next = s.begin(Arc::from([2]));
        assert_eq!((next.rev, &next.bytes[..]), (1, &[2][..]));
        assert_eq!(s.take(1, line(1)).expect("line")["board_rev"], 1);
        let want = json!({"kind": "error", "board_rev": 2, "code": "E1420",
                          "text": "cannot read board after save", "reason": "gone"});
        assert_eq!(s.unreadable("gone"), want);
        assert_eq!(s.begin(Arc::from([3])).rev, 3);
        let broken = s.take(3, Found::NoBoard("half".to_owned())).expect("line");
        assert_eq!(
            (&broken["board_rev"], &broken["reason"]),
            (&3.into(), &"half".into())
        );
    }

    /// What was finished before the change but arrives after it: from the first sight of the change
    /// on, and also when the next state runs.
    #[test]
    fn a_late_result_is_dropped() {
        let (mut s, first) = Session::new(Arc::from([1]));
        assert!(s.take(0, line(1)).is_some());
        assert!(!first.cancelled());
        s.cancel();
        assert!(first.cancelled());
        assert_eq!(s.take(0, line(2)), None);
        let second = s.begin(Arc::from([2]));
        assert_eq!(s.take(0, line(3)), None);
        assert!(s.take(1, line(1)).is_some());
        // Without a cancel before, and by a file that cannot be read.
        s.begin(Arc::from([3]));
        assert!(second.cancelled());
        assert_eq!(s.take(1, line(2)), None);
        s.unreadable("gone");
        assert_eq!((s.take(2, line(1)), s.take(3, line(1))), (None, None));
    }

    /// `changed` compares with what the reader has seen, not with a result that was dropped.
    #[test]
    fn changes_count_from_the_last_sent_result() {
        let (mut s, _) = Session::new(Arc::from([1]));
        let near = |at| Found::Check("crossings", checked(at));
        assert_eq!(changed(&s.take(0, near(5.0)).expect("line")), 0);
        s.begin(Arc::from([2]));
        s.cancel();
        assert_eq!(s.take(1, near(9.0)), None);
        s.begin(Arc::from([3]));
        assert_eq!(changed(&s.take(2, near(5.0)).expect("line")), 0);
        s.begin(Arc::from([4]));
        assert_ne!(changed(&s.take(3, near(9.0)).expect("line")), 0);
    }

    /// The same content again (C2): no new state when all results are out, else they are missing.
    #[test]
    fn content_that_is_back_runs_again_only_without_results() {
        let (mut s, _) = Session::new(Arc::from([1]));
        assert_eq!(s.take(0, Found::Done), None);
        s.cancel();
        assert!(s.back(Arc::from([1])).is_none());
        assert_eq!(s.rev, 0);
        s.begin(Arc::from([2]));
        assert_eq!(s.take(0, Found::Done), None);
        s.cancel();
        // Its end was on the way when the change was seen: the lines before it may be lost.
        assert_eq!(s.take(1, Found::Done), None);
        let again = s.back(Arc::from([2])).expect("job");
        assert_eq!((again.rev, again.cancelled()), (2, false));
    }

    /// The race itself: a worker that sends as fast as it can and never looks at its flag before a
    /// line, against a change at any moment.
    #[test]
    fn no_old_line_in_a_race() {
        let (mut s, first) = Session::new(Arc::from([0]));
        let (send, results) = sync_channel::<(u64, Found)>(8);
        let (jobs, todo) = channel::<Job>();
        let worker = std::thread::spawn(move || {
            for job in todo {
                let mut run = 0;
                loop {
                    let ended = job.cancelled();
                    run += 1;
                    if send.send((job.rev, line(run))).is_err() || ended {
                        break;
                    }
                }
            }
        });
        jobs.send(first).expect("worker");
        let mut dropped = 0;
        for rev in 0..500_u64 {
            // Lines of this state come, however many old ones are in the queue.
            let mut lines = 0;
            while lines <= rev % 7 {
                let (from, found) = results.recv().expect("result");
                match s.take(from, found) {
                    Some(line) => {
                        assert_eq!((from, &line["board_rev"]), (rev, &rev.into()));
                        lines += 1;
                    }
                    None => {
                        assert!(from < rev);
                        dropped += 1;
                    }
                }
            }
            jobs.send(s.begin(Arc::from([0]))).expect("worker");
        }
        assert!(dropped > 0);
        s.cancel();
        drop((jobs, results));
        worker.join().expect("worker");
    }

    #[test]
    fn names_of_checks() {
        let mut err = Vec::new();
        assert_eq!(
            checks("stray, kelvin,stray", &mut err),
            Ok(vec!["stray", "kelvin"])
        );
        assert_eq!(err, b"");
        assert_eq!(checks("kelvin,", &mut err), Err(2));
        assert_eq!(err, b"error E1421: unknown live check ''\n");
    }
}
