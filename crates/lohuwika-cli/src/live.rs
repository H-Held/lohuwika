// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --live <target>` (LoHuWiKa#112, `docs/api/live.md`): one JSON line per finished
//! run of `--mc` or `.step` and running statistics, while the other runs go on. `lohuwika live`
//! (LoHuWiKa#113) sends its lines the same way.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lohuwika_spice::measure::{Check, Outcome, Verdict};
use serde_json::{json, Map, Value};

use crate::{usage_error, EXIT_INPUT};

/// Version of the stream.
const VERSION: u32 = 1;
/// Time between two lines of statistics.
const EVERY: Duration = Duration::from_millis(250);
/// Largest time between two looks for new readers.
const LOOK: Duration = Duration::from_millis(20);
const BINS: usize = 20;
/// Length of the list `worst`.
const WORST: usize = 10;
/// Lines that wait for one reader, and lines a late reader still gets.
const QUEUE: usize = 1024;
/// At the end a reader may take this long for one more line.
const PATIENCE: Duration = Duration::from_millis(100);

/// Value of `--live`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    Stdout,
    File(String),
    Tcp(SocketAddr),
}

impl Target {
    /// The target of the option; the exit code after its message for a wrong one.
    pub(crate) fn parse(text: Option<&String>, err: &mut dyn Write) -> Result<Self, i32> {
        let text = text.map_or("", String::as_str);
        if text == "stdout" {
            return Ok(Self::Stdout);
        }
        if let Some(path) = text.strip_prefix("file:").filter(|p| !p.is_empty()) {
            return Ok(Self::File(path.to_owned()));
        }
        let tcp = text.strip_prefix("tcp:").and_then(|t| t.rsplit_once(':'));
        let Some((host, Ok(port))) = tcp.map(|(h, p)| (h, p.parse::<u16>())) else {
            let usage = "option --live needs stdout, file:<path> or tcp:127.0.0.1:<port>";
            return Err(usage_error(err, usage));
        };
        let host = host
            .strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .unwrap_or(host);
        let local = [
            IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
        ];
        match host.parse().ok().filter(|ip| local.contains(ip)) {
            Some(ip) => Ok(Self::Tcp(SocketAddr::new(ip, port))),
            None => {
                let _ = writeln!(err, "error E1411: --live tcp accepts only 127.0.0.1 or ::1");
                Err(crate::EXIT_USAGE)
            }
        }
    }
}

/// `--live` without runs to show.
pub(crate) fn needs_runs(err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "error E1412: --live needs --mc or --step");
    crate::EXIT_USAGE
}

/// One reader of the port. A thread of its own writes to it.
struct Reader {
    queue: Option<SyncSender<Arc<str>>>,
    /// Lines the reader did not get.
    dropped: usize,
    /// Lines given to its thread, and those its thread wrote.
    given: usize,
    written: Arc<AtomicUsize>,
}

impl Reader {
    fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(false)?;
        // Also ends a write that waits at the end of the command.
        stream.set_write_timeout(Some(PATIENCE))?;
        let _ = stream.set_nodelay(true);
        let (queue, lines) = sync_channel(QUEUE);
        let written = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&written);
        std::thread::Builder::new()
            .name("live".to_owned())
            .spawn(move || serve(stream, &lines, &count))?;
        Ok(Self {
            queue: Some(queue),
            dropped: 0,
            given: 0,
            written,
        })
    }

    /// Never waits: a line that does not fit in the queue is dropped.
    fn give(&mut self, line: &Arc<str>) {
        let taken = self.queue.as_ref();
        if taken.is_some_and(|q| q.try_send(Arc::clone(line)).is_ok()) {
            self.given += 1;
        } else {
            self.dropped += 1;
        }
    }

    /// Gives a reader that still takes lines the time for the rest. Returns the lines it missed.
    fn finish(mut self) -> usize {
        self.queue = None;
        let written = || self.written.load(Ordering::Acquire);
        let (mut seen, mut since) = (written(), Instant::now());
        while seen < self.given && since.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(1));
            let now = written();
            if now > seen {
                (seen, since) = (now, Instant::now());
            }
        }
        self.dropped + self.given - seen
    }
}

/// Writes whole lines to a reader until it is gone or nothing more comes.
fn serve(mut stream: TcpStream, lines: &Receiver<Arc<str>>, written: &AtomicUsize) {
    for line in lines {
        let mut rest = line.as_bytes();
        while !rest.is_empty() {
            match stream.write(rest) {
                Ok(0) => return,
                Ok(n) => rest = &rest[n..],
                // Slow: `Reader::finish` decides how long that is fine.
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) => {}
                Err(_) => return,
            }
        }
        written.fetch_add(1, Ordering::Release);
    }
}

/// The open port.
struct Port {
    listener: TcpListener,
    readers: Vec<Reader>,
    /// The first line and the last ones, for a reader that comes late.
    hello: Option<Arc<str>>,
    history: VecDeque<Arc<str>>,
    /// Lines that are no more in `history`.
    gone: usize,
}

impl Port {
    fn open(address: SocketAddr, err: &mut dyn Write) -> Result<Self, i32> {
        let listener = TcpListener::bind(address)
            .and_then(|l| l.set_nonblocking(true).map(|()| l))
            .and_then(|l| Ok((l.local_addr()?.port(), l)));
        match listener {
            Ok((port, listener)) => {
                let _ = writeln!(err, "notice: live port {port}");
                let _ = err.flush();
                Ok(Self {
                    listener,
                    readers: Vec::new(),
                    hello: None,
                    history: VecDeque::new(),
                    gone: 0,
                })
            }
            Err(e) => {
                let port = address.port();
                let _ = writeln!(err, "error E1410: cannot open live port {port}: {e}");
                Err(EXIT_INPUT)
            }
        }
    }

    /// Takes new readers; each gets the lines so far that are still there.
    fn look(&mut self) {
        while let Ok((stream, _)) = self.listener.accept() {
            let Ok(mut reader) = Reader::new(stream) else {
                continue;
            };
            for line in self.hello.iter().chain(&self.history) {
                reader.give(line);
            }
            reader.dropped += self.gone;
            self.readers.push(reader);
        }
    }

    fn line(&mut self, text: String) {
        self.look();
        let line: Arc<str> = text.into();
        for r in &mut self.readers {
            r.give(&line);
        }
        if self.hello.is_none() {
            self.hello = Some(line);
            return;
        }
        // With the first line a full history still fits in a queue.
        if self.history.len() == QUEUE - 1 {
            self.history.pop_front();
            self.gone += 1;
        }
        self.history.push_back(line);
    }
}

enum Sink<'a> {
    Out(&'a mut dyn Write),
    File(File, String),
    Port(Port),
    /// Somebody who sends the lines on.
    To(&'a mut dyn FnMut(Value)),
}

/// Running mean and sum of squared distances of a measurement (Welford 1962).
#[derive(Clone, Copy, Default)]
struct Running {
    n: f64,
    mean: f64,
    squares: f64,
}

impl Running {
    fn add(&mut self, v: f64) {
        self.n += 1.0;
        let d = v - self.mean;
        self.mean += d / self.n;
        self.squares += d * (v - self.mean);
    }

    /// Mean and sample standard deviation, 0 for one value.
    fn get(self) -> Option<(f64, f64)> {
        let free = (self.n - 1.0).max(1.0);
        (self.n > 0.0).then(|| (self.mean, (self.squares / free).sqrt()))
    }
}

/// Distance of a value to the next limit of its check, below 0 outside, as a part of the
/// allowed width or, with one limit, of its magnitude: comparable between checks.
fn margin(check: &Check, value: f64) -> f64 {
    let low = check.min.map(|m| value - m);
    let high = check.max.map(|m| m - value);
    let distance = low.into_iter().chain(high).fold(f64::INFINITY, f64::min);
    let scale = match (check.min, check.max) {
        (Some(a), Some(b)) => b - a,
        (Some(a), None) | (None, Some(a)) => a.abs(),
        (None, None) => 1.0,
    };
    distance / if scale > 0.0 { scale } else { 1.0 }
}

/// A checked value of one run; the smaller, the worse.
struct Bad {
    /// `None`: no value.
    margin: Option<f64>,
    run: usize,
    check: String,
}

impl Bad {
    fn worse(&self, other: &Self) -> bool {
        let key = |b: &Self| b.margin.unwrap_or(f64::NEG_INFINITY);
        let order = key(self).total_cmp(&key(other));
        order.then_with(|| self.run.cmp(&other.run)).is_lt()
    }
}

/// The stream of one command.
pub(crate) struct Live<'a> {
    sink: Sink<'a>,
    /// Lines a file or the standard output did not take.
    lost: usize,
    /// Nobody reads the standard output any more.
    closed: bool,
    seed: Option<u64>,
    /// Names of the values, of the measurements and of those with a check.
    elements: Vec<String>,
    measures: Vec<String>,
    checks: Vec<String>,
    /// Values of the measurements by run number; `None`: not finished.
    ran: Vec<Option<Vec<Option<f64>>>>,
    done: usize,
    passed: usize,
    running: Vec<Running>,
    worst: Vec<Bad>,
    /// Time of the last line of statistics.
    last: Option<Instant>,
}

impl<'a> Live<'a> {
    /// Opens the target and writes the first line. `out`: the standard output.
    pub(crate) fn open(
        target: &Target,
        out: &'a mut dyn Write,
        err: &mut dyn Write,
    ) -> Result<Self, i32> {
        let mut live = Self::silent(target, out, err)?;
        live.line(&json!({"kind": "hello", "live_version": VERSION}));
        Ok(live)
    }

    /// As [`Live::open`], the first line names the state `board_rev` too.
    pub(crate) fn open_board(
        target: &Target,
        board_rev: u64,
        out: &'a mut dyn Write,
        err: &mut dyn Write,
    ) -> Result<Self, i32> {
        let mut live = Self::silent(target, out, err)?;
        live.line(&json!({"kind": "hello", "live_version": VERSION, "board_rev": board_rev}));
        Ok(live)
    }

    /// Gives every line to `to`; without a first line.
    pub(crate) fn relay(to: &'a mut dyn FnMut(Value)) -> Self {
        Self::new(Sink::To(to))
    }

    fn silent(target: &Target, out: &'a mut dyn Write, err: &mut dyn Write) -> Result<Self, i32> {
        let sink = match target {
            Target::Stdout => Sink::Out(out),
            Target::File(path) => {
                let file = File::options().append(true).create(true).open(path);
                let file = file.map_err(|_| crate::cannot_write(err, path).code)?;
                Sink::File(file, path.clone())
            }
            Target::Tcp(address) => Sink::Port(Port::open(*address, err)?),
        };
        Ok(Self::new(sink))
    }

    fn new(sink: Sink<'a>) -> Self {
        Self {
            sink,
            lost: 0,
            closed: false,
            seed: None,
            elements: Vec::new(),
            measures: Vec::new(),
            checks: Vec::new(),
            ran: Vec::new(),
            done: 0,
            passed: 0,
            running: Vec::new(),
            worst: Vec::new(),
            last: None,
        }
    }

    /// Before the first of `total` runs. `measures`: names of the measurements and whether they
    /// have a check.
    pub(crate) fn begin(
        &mut self,
        total: usize,
        seed: Option<u64>,
        elements: &[String],
        measures: Vec<(String, bool)>,
    ) {
        self.seed = seed;
        self.elements = elements.to_vec();
        let checked = measures.iter().filter(|m| m.1).map(|m| m.0.clone());
        self.checks = checked.collect();
        self.measures = measures.into_iter().map(|m| m.0).collect();
        self.running = vec![Running::default(); self.measures.len()];
        self.ran.resize_with(total, || None);
    }

    /// Whether nobody reads the standard output any more.
    pub(crate) fn closed(&self) -> bool {
        self.closed
    }

    /// Whether a line was lost.
    pub(crate) fn failed(&self) -> bool {
        self.lost > 0
    }

    /// Whether a run has ended.
    pub(crate) fn ran(&self) -> bool {
        self.done > 0
    }

    pub(crate) fn line(&mut self, v: &Value) {
        if let Sink::To(to) = &mut self.sink {
            to(v.clone());
            return;
        }
        let text = format!("{v}\n");
        let ok = match &mut self.sink {
            Sink::Out(out) => out.write_all(text.as_bytes()).and_then(|()| out.flush()),
            Sink::File(file, _) => file.write_all(text.as_bytes()),
            Sink::Port(port) => {
                port.line(text);
                Ok(())
            }
            Sink::To(_) => Ok(()),
        };
        if let (Err(e), Sink::Out(_)) = (&ok, &self.sink) {
            self.closed |= e.kind() == ErrorKind::BrokenPipe;
        }
        self.lost += usize::from(ok.is_err());
    }

    /// How long the caller may wait for the next run before [`Live::tick`].
    pub(crate) fn wait(&self) -> Duration {
        let next = self
            .last
            .map_or(EVERY, |t| EVERY.saturating_sub(t.elapsed()));
        match self.sink {
            Sink::Port(_) => next.min(LOOK),
            _ => next,
        }
    }

    /// Looks for new readers.
    pub(crate) fn look(&mut self) {
        if let Sink::Port(port) = &mut self.sink {
            port.look();
        }
    }

    /// Looks for new readers and writes the statistics when it is time.
    pub(crate) fn tick(&mut self) {
        self.look();
        if self.last.is_some_and(|t| t.elapsed() >= EVERY) {
            self.last = Some(Instant::now());
            let stats = self.stats(false);
            self.line(&stats);
        }
    }

    /// Run `k` (from 0) with `values` ended with `outcomes`, or was stopped by the error
    /// `failed`.
    pub(crate) fn run(
        &mut self,
        k: usize,
        values: &[f64],
        outcomes: &[Outcome],
        failed: Option<&str>,
    ) {
        let run = k + 1;
        let outcomes = if failed.is_some() { &[] } else { outcomes };
        let mut meas = Map::new();
        // A run that failed passes no check.
        let fail = |name: &String| (name.clone(), Value::from("fail"));
        let mut checks: Map<String, Value> = self.checks.iter().map(fail).collect();
        let mut bad = Vec::new();
        for o in outcomes {
            meas.insert(o.name.clone(), json!(o.value));
            if let Some(check) = &o.check {
                let pass = o.verdict == Verdict::Pass;
                checks.insert(o.name.clone(), if pass { "pass" } else { "fail" }.into());
                bad.push((o.name.clone(), o.value.map(|v| margin(check, v))));
            }
        }
        if failed.is_some() {
            bad.extend(self.checks.iter().map(|c| (c.clone(), None)));
        }
        for (check, margin) in bad {
            let new = Bad { margin, run, check };
            let at = self.worst.partition_point(|b| !new.worse(b));
            self.worst.insert(at, new);
            self.worst.truncate(WORST);
        }

        let passed = failed.is_none() && crate::step_cmd::passed(outcomes);
        self.done += 1;
        self.passed += usize::from(passed);
        let found: Vec<Option<f64>> = outcomes.iter().map(|o| o.value).collect();
        for (r, v) in self.running.iter_mut().zip(&found) {
            if let Some(v) = v {
                r.add(*v);
            }
        }
        if let Some(slot) = self.ran.get_mut(k) {
            *slot = Some(found);
        }

        let named = self.elements.iter().cloned().zip(values);
        let named: Map<String, Value> = named.map(|(n, v)| (n, json!(v))).collect();
        let mut line = json!({
            "kind": "mc_run",
            "run": run,
            "seed": self.seed,
            "values": named,
            "meas": meas,
            "checks": checks,
        });
        if let Some(code) = failed {
            line["error"] = code.into();
        }
        self.line(&line);
        if self.last.is_none() {
            // The first run already gives a picture.
            self.last = Some(Instant::now());
            let stats = self.stats(false);
            self.line(&stats);
        }
        self.tick();
    }

    /// The last statistics, then [`Live::close`].
    pub(crate) fn finish(mut self, err: &mut dyn Write) -> bool {
        let stats = self.stats(true);
        self.line(&stats);
        self.close(err)
    }

    /// Tells what a reader missed. Returns whether a file is incomplete.
    pub(crate) fn close(self, err: &mut dyn Write) -> bool {
        let lost = self.lost > 0;
        match self.sink {
            Sink::Out(_) if lost => {
                crate::cannot_write(err, "stdout");
            }
            Sink::File(_, path) if lost => {
                crate::cannot_write(err, &path);
            }
            Sink::Port(port) => {
                for (k, r) in port.readers.into_iter().enumerate() {
                    let dropped = r.finish();
                    if dropped > 0 {
                        let _ = writeln!(
                            err,
                            "notice: --live: reader {} was too slow, {dropped} lines dropped",
                            k + 1
                        );
                    }
                }
            }
            _ => {}
        }
        lost
    }

    /// Statistics over the runs so far. The last ones are the numbers of the table of `--mc`:
    /// the same function over the values in run order.
    fn stats(&self, end: bool) -> Value {
        let mut meas = Map::new();
        for (m, name) in self.measures.iter().enumerate() {
            let values: Vec<f64> = self
                .ran
                .iter()
                .flatten()
                .filter_map(|r| r.get(m).copied().flatten())
                .collect();
            let low = values.iter().copied().reduce(f64::min);
            let high = values.iter().copied().reduce(f64::max);
            let stats = if end {
                lohuwika_math::random::mean_sigma(&values)
            } else {
                self.running[m].get()
            };
            let range = low.zip(high);
            meas.insert(
                name.clone(),
                json!({
                    "min": low,
                    "max": high,
                    "mean": stats.map(|s| s.0),
                    "sigma": stats.map(|s| s.1),
                    "hist": range.map(|(a, b)| histogram(&values, a, b)),
                }),
            );
        }
        let part = self.passed as f64 / self.done as f64;
        let worst = |b: &Bad| json!({"run": b.run, "check": b.check, "margin": b.margin});
        json!({
            "kind": "mc_stats",
            "done": self.done,
            "total": self.ran.len(),
            "meas": meas,
            "yield": (!self.checks.is_empty() && self.done > 0).then_some(part),
            "worst": self.worst.iter().map(worst).collect::<Vec<_>>(),
        })
    }
}

/// Counts of `values` in [`BINS`] equal parts of `[low, high]`; the highest value belongs to the
/// last part. Without a width all are in the first.
fn histogram(values: &[f64], low: f64, high: f64) -> Value {
    let width = (high - low) / BINS as f64;
    let mut counts = [0_u64; BINS];
    for v in values {
        let part = if width > 0.0 { (v - low) / width } else { 0.0 };
        // 0 <= part <= BINS.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = (part as usize).min(BINS - 1);
        counts[k] += 1;
    }
    let edge = |k: usize| {
        if k == BINS {
            high
        } else {
            low + width * k as f64
        }
    };
    json!({"edges": (0..=BINS).map(edge).collect::<Vec<_>>(), "counts": counts})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets() {
        let parse = |t: &str| {
            let mut err = Vec::new();
            let r = Target::parse(Some(&t.to_owned()), &mut err);
            r.map_err(|c| (c, String::from_utf8(err).expect("text")))
        };
        assert_eq!(parse("stdout"), Ok(Target::Stdout));
        assert_eq!(parse("file:a:b"), Ok(Target::File("a:b".to_owned())));
        for (t, want) in [
            ("tcp:127.0.0.1:9000", "127.0.0.1:9000"),
            ("tcp:[::1]:1", "[::1]:1"),
        ] {
            assert_eq!(parse(t), Ok(Target::Tcp(want.parse().expect("address"))));
        }
        for t in [
            "tcp:10.0.0.5:9000",
            "tcp:localhost:9000",
            "tcp:127.0.0.2:1",
            "tcp:0.0.0.0:1",
        ] {
            let want = "error E1411: --live tcp accepts only 127.0.0.1 or ::1\n";
            assert_eq!(parse(t), Err((2, want.to_owned())));
        }
        for t in ["", "file:", "tcp:127.0.0.1", "tcp:127.0.0.1:x", "udp:1"] {
            let want = "lohuwika: error: option --live needs stdout, file:<path> or \
                        tcp:127.0.0.1:<port>\nRun 'lohuwika --help' for usage.\n";
            assert_eq!(parse(t), Err((2, want.to_owned())));
        }
    }

    #[test]
    fn histogram_counts_every_value_once() {
        let v: Vec<f64> = (0..=40).map(f64::from).collect();
        let h = histogram(&v, 0.0, 40.0);
        let edges = h["edges"].as_array().expect("edges");
        assert_eq!(
            (edges.len(), &edges[0], &edges[20]),
            (21, &json!(0.0), &json!(40.0))
        );
        let mut want = vec![2; 20];
        want[19] = 3;
        assert_eq!(h["counts"], json!(want));
        // No width: no division by zero.
        let h = histogram(&[5.0, 5.0], 5.0, 5.0);
        assert_eq!(h["counts"][0], 2);
        assert_eq!(h["edges"][20], 5.0);
    }

    #[test]
    fn margins_are_parts_of_the_allowed_width() {
        let check = |min, max| Check { min, max };
        assert_eq!(margin(&check(Some(4.0), Some(6.0)), 5.5), 0.25);
        assert_eq!(margin(&check(Some(4.0), Some(6.0)), 7.0), -0.5);
        assert_eq!(margin(&check(None, Some(-2.0)), -3.0), 0.5);
        assert_eq!(margin(&check(Some(0.0), None), 3.0), 3.0);
    }

    #[test]
    fn running_statistics_equal_the_definition() {
        let v = [3.0, -1.0, 4.5, 9.25];
        let mut r = Running::default();
        assert_eq!(r.get(), None);
        r.add(v[0]);
        assert_eq!(r.get(), Some((3.0, 0.0)));
        v[1..].iter().for_each(|x| r.add(*x));
        let (mean, sigma) = lohuwika_math::random::mean_sigma(&v).expect("values");
        let got = r.get().expect("values");
        assert!((got.0 - mean).abs() < 1e-14 && (got.1 - sigma).abs() < 1e-14);
    }
}
