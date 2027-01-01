// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Time loop of a co-simulation (R6 of LoHuWiKa#057, DRAFT section 7): the engine computes
//! a window speculatively, grants it with `advance`, and rolls back to its snapshot after
//! an early stop.
//!
//! One window:
//! 1. Snapshot `S` at the circuit time `T`. Run on with
//!    [`Transient::advance_past`] to `T + max step` (no breakpoint), longer while a UART
//!    frame on an input pin is open. `until` = time reached, rounded up to ps.
//! 2. Input events from the new samples (threshold crossings, UART bytes).
//! 3. Per endpoint: `checkpoint` (capability agreed, and an `in`, `touch` or `adc` pin or a second
//!    endpoint), inputs in `[t_acc, until]`, `advance`. An early stop at `t_e` shrinks
//!    `until` for the endpoints after it.
//! 4. Early stop: restore `S`, land on `t_e`. An endpoint with checkpoint that ran past
//!    `t_e`, or that got other inputs or `sample` answers than this engine run gives:
//!    `restore` and run to `t_e` again. If one now stops earlier, again with that `t_e`.
//!    So the order of the endpoints does not change the result.
//! 5. Set the output events as drive segments. Without checkpoint an input found before
//!    the time an endpoint has run to goes out late at `t_acc`, and a `sample` answer after
//!    `t_e` stays as it is (notices).
//!
//! UART input (LoHuWiKa#154): a byte has the time of its start bit, but an output event
//! inside the frame can still change it. With checkpoint step 4 takes the byte back.
//! A byte that is late anyway goes out only when the engine run with its whole frame is kept
//! (LoHuWiKa#156): an answer to it then changes nothing before it.

use std::io::Write;
use std::time::{Duration, Instant};

use lohuwika_core::sim::circuit::{
    ps_to_s, AnalogSegment, Circuit, DriveSegment, PinDrive, Sample, Settings, SimResult, Transient,
};

use crate::config::{Config, Mode, PinConfig};
use crate::error::CosimError;
use crate::pins::{
    frame_ps, pulses_segment, pwm_segments, uart_segment, Detector, PwmRun, RxByte, UartRx,
};
use crate::protocol::{Incoming, Uart};
use crate::session::Session;

/// Node of a pin and its driver index (`out` and `dac` pins).
type PinNode = (usize, Option<usize>);
/// Notices of a run and the first error of its events sink.
type Reports = (Vec<String>, Option<std::io::Error>);

/// Inputs sent before a grant: (index in `Ep::inputs`, event), and the late ones as in
/// [`Stop::late`].
type Sent = (Vec<(usize, InEvent)>, Vec<(usize, u64)>);

/// Tries of one window that follow an ever earlier stop; after them the window shrinks.
const MAX_TRIES: usize = 16;

/// How an endpoint ended its grant.
struct Stop {
    at: u64,
    events: Vec<Incoming>,
    /// Answers to `sample`: time, pin index, volts.
    samples: Vec<(u64, usize, f64)>,
    /// Inputs sent late: pin index, time sent.
    late: Vec<(usize, u64)>,
}

/// Supply currents that follow the firmware (LoHuWiKa#106).
pub trait Power {
    /// The run `tr` has started; `parts`: the parts tied to endpoints.
    ///
    /// # Errors
    /// Text of the error, which ends the run.
    fn start(&mut self, tr: &mut Transient<'_>, parts: &[(&str, &str)]) -> Result<(), CosimError>;

    /// `power` message for `part` at `t` ps. Returns a notice, if any.
    ///
    /// # Errors
    /// Text of the error, which ends the run.
    fn change(
        &mut self,
        tr: &mut Transient<'_>,
        part: &str,
        t: u64,
        state: (&str, &str),
        clock_hz: Option<u64>,
    ) -> Result<Option<String>, CosimError>;
}

/// Where the wall time of a run went (LoHuWiKa#364). The parts add up to `total`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Times {
    /// From the check of the pins to the last `bye`.
    pub total: Duration,
    /// Operating point, steps, snapshots and restores of the circuit.
    pub solver: Duration,
    /// Waiting for the endpoints. With several endpoints one after the other.
    pub emulator: Duration,
}

impl Times {
    /// Messages, input events and bookkeeping between the solver and the endpoints.
    #[must_use]
    pub fn exchange(&self) -> Duration {
        let parts = self.solver + self.emulator;
        self.total.saturating_sub(parts)
    }
}

/// Result of [`run`].
#[derive(Debug)]
pub struct Outcome {
    /// Samples up to the accepted time; on error up to the last time every endpoint had
    /// accepted.
    pub result: SimResult,
    /// Set on error: the CSV ends with `# stopped at <t> s`.
    pub stopped_at: Option<f64>,
    pub error: Option<CosimError>,
    /// Notices: late inputs and late `sample` answers once per pin, each UART frame error.
    pub notices: Vec<String>,
    /// First failed write or flush of the events sink; nothing is written after it. The run
    /// itself goes on to its end.
    pub events_error: Option<std::io::Error>,
    /// Messages of every session (`>` sent, `<` received), for tests and debugging.
    pub log: Vec<String>,
    pub times: Times,
}

/// Payload of an input event.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Payload {
    Level(bool),
    Byte(u8),
}

/// Input event of one pin, time in ps.
#[derive(Debug, Clone, Copy, PartialEq)]
struct InEvent {
    t: u64,
    p: Payload,
}

/// Signal state of one input pin: detector, UART receiver, events so far.
#[derive(Debug, Clone)]
struct InPin {
    det: Detector,
    rx: Option<UartRx>,
    events: Vec<InEvent>,
    /// Start times (seconds) of the UART frames dropped in the open window.
    dropped: Vec<f64>,
}

/// One pin of one endpoint, resolved against the circuit.
struct Pin<'c> {
    cfg: &'c PinConfig,
    /// Node index of the net.
    node: usize,
    /// Pin driver (`out`) or analog driver (`dac`).
    driver: Option<usize>,
}

struct Ep<'c> {
    s: Session,
    pins: Vec<Pin<'c>>,
    /// Input pins of this endpoint: indices into `inputs` of the run, ascending.
    inputs: Vec<usize>,
    /// Inputs the endpoint has applied, per entry of `inputs`.
    applied: Vec<Vec<InEvent>>,
    /// Gets a `checkpoint` in every window.
    checkpoint: bool,
}

fn ps_ceil(t: f64) -> u64 {
    (t * 1e12).ceil().max(0.0) as u64
}

fn ps_round(t: f64) -> u64 {
    (t * 1e12).round().max(0.0) as u64
}

fn sim_error(e: &lohuwika_core::Error) -> CosimError {
    CosimError::new("E1013", format!("simulation failed: {}", e.message()))
}

/// Samples of the run so far.
fn samples<'a>(tr: &'a Transient<'_>) -> &'a [Sample] {
    tr.result().map(|r| r.samples.as_slice()).unwrap_or(&[])
}

/// Whether `events` starts with the payloads of `applied` (the times may differ).
fn same_start(applied: &[InEvent], events: &[InEvent]) -> bool {
    applied.len() <= events.len() && applied.iter().zip(events).all(|(a, f)| a.p == f.p)
}

/// Level after the last level event of `events`; low without one.
fn last_level(events: &[InEvent]) -> bool {
    events
        .iter()
        .rev()
        .find_map(|e| match e.p {
            Payload::Level(l) => Some(l),
            Payload::Byte(_) => None,
        })
        .unwrap_or(false)
}

/// First level event of `events` that the endpoint did not get, of a level pin with `applied`
/// so far. After a resync the payloads differ from the start: then only a different last
/// level is lost, at the time of the last event.
fn lost_level<'a>(applied: &[InEvent], events: &'a [InEvent]) -> Option<&'a InEvent> {
    if same_start(applied, events) {
        events.get(applied.len())
    } else if last_level(applied) == last_level(events) {
        None
    } else {
        events.last()
    }
}

/// Half a UART frame of pin `cfg` in ps: two bytes closer than that are the same frame.
fn half_frame(cfg: &PinConfig) -> u64 {
    frame_ps(cfg.uart_format, cfg.uart_baud.unwrap_or(1)) / 2
}

/// Whether the endpoint has the byte of frame `f`: its start is not after the last byte of
/// `applied`. Value and start can have changed since.
fn has_byte(applied: &[InEvent], f: &InEvent, cfg: &PinConfig) -> bool {
    applied.last().is_some_and(|a| f.t <= a.t + half_frame(cfg))
}

/// The event of the frame of byte `a` in `events` (ascending times).
fn same_frame<'a>(events: &'a [InEvent], a: &InEvent, cfg: &PinConfig) -> Option<&'a InEvent> {
    let half = half_frame(cfg);
    let k = events.partition_point(|f| f.t + half < a.t);
    events.get(k).filter(|f| f.t <= a.t + half)
}

/// Notice for a byte of `pin` that differs from the final engine run, whose frame starts at `t`.
fn changed_frame(notices: &mut Vec<String>, pin: &str, t: u64) {
    let head = format!("cosim: {pin}: UART byte sent before an output event changed its frame");
    let rest = format!("at {} s (no checkpoint)", ps_to_s(t));
    notice_once(notices, &head, &rest);
}

/// Add the notice `<head> <rest>`, unless one with the same `head` is there.
fn notice_once(notices: &mut Vec<String>, head: &str, rest: &str) {
    if !notices.iter().any(|n| n.starts_with(head)) {
        notices.push(format!("{head} {rest}"));
    }
}

/// Seconds as JSON number text.
fn seconds(ps: u64) -> serde_json::Value {
    serde_json::Number::from_f64(ps_to_s(ps)).map_or(serde_json::Value::Null, Into::into)
}

/// Resolve `net` in the circuit: exact name, else the one name equal without case.
fn find_net(c: &Circuit, net: &str) -> Option<usize> {
    let names = c.node_names();
    if let Some(i) = names.iter().position(|n| n == net) {
        return Some(i);
    }
    let lower: Vec<usize> = names
        .iter()
        .enumerate()
        .filter(|(_, n)| n.eq_ignore_ascii_case(net))
        .map(|(i, _)| i)
        .collect();
    (lower.len() == 1).then(|| lower[0])
}

/// Check nets (E1025) and drivers (E1026) of `cfg` against `circuit`; add the pin drivers.
/// Returns per endpoint and pin: node and driver index.
///
/// # Errors
/// E1025, E1026, or a driver the circuit refuses (E1027).
pub fn connect_pins(circuit: &mut Circuit, cfg: &Config) -> Result<Vec<Vec<PinNode>>, CosimError> {
    let mut nodes = Vec::new();
    let mut drivers: Vec<(usize, String)> = Vec::new();
    for e in &cfg.endpoints {
        let mut row = Vec::new();
        for p in &e.pins {
            let Some(node) = find_net(circuit, &p.net) else {
                return Err(CosimError::new(
                    "E1025",
                    format!("cosim pin {}: unknown net '{}'", p.pin, p.net),
                ));
            };
            if p.mode.drives() {
                let me = format!("{}.{}", e.name, p.pin);
                if let Some((_, other)) = drivers.iter().find(|(n, _)| *n == node) {
                    return Err(CosimError::new(
                        "E1026",
                        format!(
                            "net '{}' driven by two endpoint pins ({other}, {me})",
                            circuit.node_names()[node]
                        ),
                    ));
                }
                drivers.push((node, me));
            }
            row.push(node);
        }
        nodes.push(row);
    }
    // Only now change the circuit: nothing is connected after an error.
    let mut out = Vec::new();
    for (e, row) in cfg.endpoints.iter().zip(nodes) {
        let mut r = Vec::new();
        for (p, node) in e.pins.iter().zip(row) {
            let name = circuit.node_names()[node].clone();
            let driver = match p.mode {
                Mode::Out => {
                    let drive = PinDrive {
                        low: p.v_low,
                        high: p.v_high,
                        ohms: p.r_out,
                        edge: p.t_edge,
                    };
                    Some(circuit.pin_driver(&name, drive, false))
                }
                Mode::Dac => Some(circuit.analog_driver(&name, p.r_out, p.t_edge)),
                Mode::In | Mode::Adc | Mode::Touch => None,
            };
            let driver = driver.transpose().map_err(|err| {
                CosimError::new("E1027", format!("cosim pin {}: {}", p.pin, err.message()))
            })?;
            r.push((node, driver));
        }
        out.push(r);
    }
    Ok(out)
}

/// The run state shared by the window steps.
struct Loop<'c, 'w, 'p> {
    tr: Transient<'c>,
    eps: Vec<Ep<'c>>,
    inputs: Vec<InPin>,
    /// Owner of each input: (endpoint, pin index).
    owner: Vec<(usize, usize)>,
    /// Index of the next sample the detectors read.
    next_sample: usize,
    events: Option<&'w mut dyn Write>,
    events_error: Option<std::io::Error>,
    notices: Vec<String>,
    /// Event lines of the open window `(t, line)`.
    window_log: Vec<(u64, String)>,
    /// Number of events per input at the start of the window: no early stop changes them.
    settled: Vec<usize>,
    /// Running `pwm` with `pin_n`: drivers of `pin` and `pin_n`.
    pwm: Vec<([usize; 2], PwmRun)>,
    power: Option<&'p mut dyn Power>,
    /// Part per endpoint.
    parts: Vec<Option<&'c str>>,
    stop: f64,
    stop_ps: u64,
    window: f64,
    /// Time in the solver.
    solver: Duration,
}

/// Run the co-simulation of `circuit` (pin drivers already added by [`connect_pins`],
/// sessions open) for `settings`; output events log to `events` (`--events`).
fn run_loop<'c>(
    circuit: &'c Circuit,
    settings: &'c Settings,
    eps: Vec<Ep<'c>>,
    events: Option<&mut dyn Write>,
    mut power: Option<&mut dyn Power>,
    parts: Vec<Option<&'c str>>,
) -> (
    Transient<'c>,
    Vec<Ep<'c>>,
    Reports,
    Duration,
    Result<(), CosimError>,
) {
    let mut tr = Transient::new();
    let begin = Instant::now();
    let ran = tr.start(circuit, settings);
    let started = begin.elapsed();
    if let Err(e) = ran {
        return (tr, eps, Reports::default(), started, Err(sim_error(&e)));
    }
    let mut notices = Vec::new();
    if let Some(p) = power.as_mut() {
        let tied: Vec<(&str, &str)> = eps
            .iter()
            .zip(&parts)
            .filter_map(|(ep, part)| Some((ep.s.name.as_str(), (*part)?)))
            .collect();
        if let Err(e) = p.start(&mut tr, &tied) {
            return (tr, eps, Reports::default(), started, Err(e));
        }
        for (ep, part) in eps.iter().zip(&parts) {
            if let (Some(part), false) = (part, ep.s.agreed("power")) {
                notices.push(format!(
                    "cosim: {}: endpoint sends no power messages; {part} stays in its default power states",
                    ep.s.name
                ));
            }
        }
    }
    let mut inputs = Vec::new();
    let mut owner = Vec::new();
    let mut eps = eps;
    let several = eps.len() > 1;
    for (ei, ep) in eps.iter_mut().enumerate() {
        let reads = ep.pins.iter().any(|p| !p.cfg.mode.drives());
        ep.checkpoint = ep.s.agreed("checkpoint") && (several || reads);
        for (pi, p) in ep.pins.iter().enumerate() {
            if p.cfg.mode.has_thresholds() {
                ep.inputs.push(inputs.len());
                inputs.push(InPin {
                    det: Detector::new(p.cfg.threshold_low, p.cfg.threshold_high),
                    rx: None,
                    events: Vec::new(),
                    dropped: Vec::new(),
                });
                owner.push((ei, pi));
                ep.applied.push(Vec::new());
            }
        }
    }
    let mut lp = Loop {
        tr,
        eps,
        inputs,
        owner,
        next_sample: 0,
        events,
        events_error: None,
        notices,
        window_log: Vec::new(),
        settled: Vec::new(),
        pwm: Vec::new(),
        power,
        parts,
        stop: settings.stop,
        stop_ps: ps_ceil(settings.stop),
        window: settings.max_step,
        solver: started,
    };
    lp.start_levels();
    let r = lp.run();
    // A buffered sink often reports a full disk only here.
    lp.write_events(|w| w.flush());
    let reports = (lp.notices, lp.events_error);
    (lp.tr, lp.eps, reports, lp.solver, r)
}

impl Loop<'_, '_, '_> {
    /// Start levels of the input pins from the first sample; level 1 is sent at t = 0.
    fn start_levels(&mut self) {
        self.read_samples();
        for k in 0..self.inputs.len() {
            let (ei, pi) = self.owner[k];
            let cfg = self.eps[ei].pins[pi].cfg;
            let level = self.inputs[k].det.level();
            if let Some(baud) = cfg.uart_baud {
                self.inputs[k].rx = Some(UartRx::new(baud, cfg.uart_format, level));
            } else if level {
                self.inputs[k].events.push(InEvent {
                    t: 0,
                    p: Payload::Level(true),
                });
            }
        }
    }

    /// Feed the samples recorded since the last call to the detectors.
    fn read_samples(&mut self) {
        let all = samples(&self.tr);
        for s in &all[self.next_sample..] {
            for (inp, &(ei, pi)) in self.inputs.iter_mut().zip(&self.owner) {
                let node = self.eps[ei].pins[pi].node;
                let v = s.volts.get(node).copied().unwrap_or(0.0);
                if let Some((tc, level)) = inp.det.sample(s.time, v) {
                    match inp.rx.as_mut() {
                        Some(rx) => rx.change(tc, level),
                        None => inp.events.push(InEvent {
                            t: ps_round(tc),
                            p: Payload::Level(level),
                        }),
                    }
                }
                if let Some(rx) = inp.rx.as_mut() {
                    while let Some(b) = rx.poll(s.time) {
                        match b {
                            RxByte::Byte(t, byte) => inp.events.push(InEvent {
                                t: ps_round(f64::from_bits(t)),
                                p: Payload::Byte(byte),
                            }),
                            RxByte::Bad(t) => inp.dropped.push(f64::from_bits(t)),
                        }
                    }
                }
            }
        }
        self.next_sample = all.len();
    }

    /// End of the open UART frames (seconds), if any.
    fn open_frames(&self) -> Option<f64> {
        self.inputs
            .iter()
            .filter_map(|i| i.rx.as_ref().and_then(UartRx::frame_end))
            .reduce(f64::max)
    }

    /// `f` on the run of the circuit, with its time in `solver`.
    fn engine<T>(
        &mut self,
        f: impl FnOnce(&mut Transient<'_>) -> lohuwika_core::Result<T>,
    ) -> Result<T, CosimError> {
        let begin = Instant::now();
        let done = f(&mut self.tr);
        self.solver += begin.elapsed();
        done.map_err(|e| sim_error(&e))
    }

    /// Volts of node `node` at `t` ps, linear between the samples.
    fn volts_at(samples: &[Sample], node: usize, t: u64) -> f64 {
        let t = ps_to_s(t);
        let k = samples.partition_point(|s| s.time < t);
        let v = |i: usize| samples[i].volts.get(node).copied().unwrap_or(0.0);
        if k == 0 {
            return samples.first().map_or(0.0, |_| v(0));
        }
        if k >= samples.len() {
            return v(samples.len() - 1);
        }
        let (a, b) = (&samples[k - 1], &samples[k]);
        if b.time <= a.time {
            return v(k);
        }
        v(k - 1) + (v(k) - v(k - 1)) * (t - a.time) / (b.time - a.time)
    }

    fn log_event(&mut self, ep: &str, pin: &str, t: u64, kind: &str, value: serde_json::Value) {
        if self.events.is_some() {
            let line = serde_json::json!({
                "t": seconds(t),
                "endpoint": ep,
                "pin": pin,
                "kind": kind,
                "value": value,
            });
            self.window_log.push((t, line.to_string()));
        }
    }

    /// Write the events of the committed window, in time order.
    fn flush_log(&mut self) {
        let mut lines = std::mem::take(&mut self.window_log);
        lines.sort_by_key(|l| l.0);
        self.write_events(|w| lines.iter().try_for_each(|(_, line)| writeln!(w, "{line}")));
    }

    /// Call `f` with the events sink, if there is one without an error so far; keep its error.
    fn write_events(&mut self, f: impl FnOnce(&mut dyn Write) -> std::io::Result<()>) {
        if let (Some(w), None) = (self.events.as_mut(), &self.events_error) {
            self.events_error = f(&mut **w).err();
        }
    }

    fn run(&mut self) -> Result<(), CosimError> {
        loop {
            let done = self.eps.iter().all(|e| e.s.t_acc >= self.stop_ps);
            let now = self.tr.time().unwrap_or(0.0);
            if done && now >= self.stop {
                break;
            }
            self.window_step(now)?;
            // No step left although `now < stop`: the engine is at its end (`run_past`).
            if done && self.tr.time().unwrap_or(0.0) <= now {
                break;
            }
        }
        self.lost_inputs();
        Ok(())
    }

    /// Notices at the end of the run for inputs that came when their endpoint was at the stop
    /// time already, and for bytes without a frame in the final engine run.
    fn lost_inputs(&mut self) {
        for ep in self.eps.iter().filter(|ep| !ep.checkpoint) {
            for (&k, applied) in ep.inputs.iter().zip(&ep.applied) {
                let cfg = ep.pins[self.owner[k].1].cfg;
                let events = &self.inputs[k].events;
                let lost = if cfg.uart_baud.is_some() {
                    // The final frame is bad or gone (LoHuWiKa#156).
                    let gone = |a: &&InEvent| same_frame(events, a, cfg).is_none();
                    if let Some(a) = applied.iter().find(gone) {
                        let pin = format!("{}.{}", ep.s.name, cfg.pin);
                        changed_frame(&mut self.notices, &pin, a.t);
                    }
                    events.iter().find(|f| !has_byte(applied, f, cfg))
                } else {
                    lost_level(applied, events)
                };
                if let Some(f) = lost {
                    self.notices.push(format!(
                        "cosim: {}.{}: input at {} s lost: the endpoint is at the stop time (no checkpoint)",
                        ep.s.name,
                        cfg.pin,
                        ps_to_s(f.t)
                    ));
                }
            }
        }
    }

    /// Run on from `from` (time reached) to `t` or past it; returns the time reached. The
    /// engine takes a target up to 1e-14 s ahead as reached and makes no step: aim further
    /// then. A result of `from` means that the engine is at the stop time.
    fn run_past(&mut self, from: f64, t: f64) -> Result<f64, CosimError> {
        let mut target = t.min(self.stop);
        let mut ahead = self.window;
        loop {
            let reached = self.engine(|tr| tr.advance_past(target))?;
            if reached > from || target >= self.stop {
                return Ok(reached);
            }
            target = (target + ahead).min(self.stop);
            ahead *= 2.0;
        }
    }

    /// Land on `te` ps. The last ps can lie after a stop time between two ps: land on the
    /// stop time then.
    fn land(&mut self, te: u64) -> Result<(), CosimError> {
        let t = ps_to_s(te).min(self.stop);
        self.engine(|tr| tr.advance_to(t))
    }

    /// One window from circuit time `now`.
    fn window_step(&mut self, now: f64) -> Result<(), CosimError> {
        let saved = self.engine(|tr| tr.snapshot())?;
        let saved_inputs = self.inputs.clone();
        let saved_next = self.next_sample;
        self.settled = self.inputs.iter().map(|i| i.events.len()).collect();
        let saved_applied: Vec<Vec<Vec<InEvent>>> =
            self.eps.iter().map(|e| e.applied.clone()).collect();
        // 1. Speculate.
        let mut reached = self.run_past(now, now + self.window)?;
        self.read_samples();
        while let Some(end) = self.open_frames() {
            if reached >= self.stop || end <= reached {
                break;
            }
            let before = reached;
            reached = self.run_past(before, end)?;
            if reached <= before {
                break;
            }
            self.read_samples();
        }
        let mut until = ps_ceil(reached).min(self.stop_ps);
        if reached >= self.stop || reached <= now {
            until = self.stop_ps;
        }
        // A late byte of the last window goes out in the next one: leave 1 ps for it. Not
        // again when this window starts there.
        let hold = until == self.stop_ps && ps_ceil(now) + 1 < until && self.waiting_byte();
        if hold {
            until -= 1;
        }
        // 2./3. Inputs and advance per endpoint.
        let mut checkpoints: Vec<Option<u64>> = vec![None; self.eps.len()];
        let mut stops: Vec<Option<Stop>> = Vec::new();
        let mut earliest: Option<u64> = None;
        for (ei, checkpoint) in checkpoints.iter_mut().enumerate() {
            let grant = earliest.unwrap_or(until);
            if self.eps[ei].s.t_acc >= grant {
                stops.push(None);
                continue;
            }
            if self.eps[ei].checkpoint {
                *checkpoint = Some(self.eps[ei].s.checkpoint(0)?);
            }
            let stop = self.grant(ei, grant)?;
            if stop.at < grant || !stop.events.is_empty() {
                earliest = Some(stop.at);
            }
            stops.push(Some(stop));
        }
        // The engine ends there too: an output event in the last ps needs a state before it.
        if hold {
            earliest = earliest.or(Some(until));
        }
        // 4. Early stop: the engine run that is kept ends at t_e. Every endpoint with a
        // checkpoint ends there too, with the inputs and `sample` answers of this run.
        if let Some(mut te) = earliest {
            for tries in 1.. {
                if ps_to_s(te).min(self.stop) < self.tr.time().unwrap_or(0.0) {
                    self.engine(|tr| tr.restore(&saved))?;
                    self.inputs.clone_from(&saved_inputs);
                    self.next_sample = saved_next;
                }
                self.land(te)?;
                self.read_samples();
                let mut next = te;
                for (ei, stop) in stops.iter_mut().enumerate() {
                    let (Some(at), Some(s)) = (checkpoints[ei], stop.as_ref()) else {
                        continue;
                    };
                    // At the checkpoint itself there is no time to grant.
                    if s.at <= te && (at >= te || self.matches(ei, s, at, &saved_applied[ei])) {
                        continue;
                    }
                    self.restore_endpoint(ei, at, &saved_applied[ei])?;
                    let again = if at < next {
                        self.grant(ei, next)?
                    } else {
                        Stop {
                            at,
                            events: Vec::new(),
                            samples: Vec::new(),
                            late: Vec::new(),
                        }
                    };
                    next = next.min(again.at.max(at));
                    *stop = Some(again);
                }
                if next == te {
                    break;
                }
                te = next;
                if tries >= MAX_TRIES {
                    // An endpoint that does not repeat itself: shorter window, at least 1 ps.
                    let start = checkpoints.iter().flatten().min().copied().unwrap_or(te);
                    te = te.min((start + te.saturating_sub(start) / 2).max(start + 1));
                }
            }
            self.late_samples(te, &stops);
        }
        // Commit: notices, output events, log of every event of the window in time order.
        self.input_notices(&stops);
        for (ei, stop) in stops.into_iter().enumerate() {
            for m in stop.into_iter().flat_map(|s| s.events) {
                self.apply_output(ei, &m)?;
            }
        }
        self.log_inputs(&saved_applied);
        self.flush_log();
        Ok(())
    }

    /// Whether the inputs and `sample` answers endpoint `ei` got in this window up to `stop`
    /// are those of the engine run up to there. `at`, `before`: its time and applied inputs at
    /// the start of the window.
    fn matches(&self, ei: usize, stop: &Stop, at: u64, before: &[Vec<InEvent>]) -> bool {
        let ep = &self.eps[ei];
        let inputs = ep.inputs.iter().zip(&ep.applied).zip(before);
        let same_inputs = inputs.into_iter().all(|((&k, applied), before)| {
            let events = &self.inputs[k].events;
            let new = before.len().min(applied.len());
            // An input exactly at an own event can still go out at the new `t_acc`.
            let missing = |f: &InEvent| f.t < stop.at || f.t == stop.at && stop.events.is_empty();
            // From a byte that waits on, nothing went out.
            let sent = |&(i, f): &(usize, &InEvent)| !self.waits(ep, k, i, f, at);
            events.get(new..applied.len()) == Some(&applied[new..])
                && !(applied.len()..)
                    .zip(&events[applied.len()..])
                    .take_while(sent)
                    .any(|(_, f)| missing(f))
        });
        let samples = samples(&self.tr);
        same_inputs
            && stop.samples.iter().all(|&(t, pin, volts)| {
                Self::volts_at(samples, ep.pins[pin].node, t).to_bits() == volts.to_bits()
            })
    }

    /// Whether event `i` of input `k`, `f`, is a late byte that an early stop can still change:
    /// it waits for the next window. `t_acc`: time of its endpoint `ep`. With checkpoint also a
    /// byte exactly there: an answer at once leaves no time to take it back.
    fn waits(&self, ep: &Ep<'_>, k: usize, i: usize, f: &InEvent, t_acc: u64) -> bool {
        matches!(f.p, Payload::Byte(_))
            && (f.t < t_acc || ep.checkpoint && f.t == t_acc)
            && i >= self.settled[k]
    }

    /// Whether an endpoint has to wait for a UART byte before its last ps:
    /// the byte is late and found in this window, or an output event of another endpoint can
    /// still make a byte of a wrong frame.
    fn waiting_byte(&self) -> bool {
        let several = self.eps.len() > 1;
        self.eps.iter().any(|ep| {
            let waits = |(&k, applied): (&usize, &Vec<InEvent>)| {
                let cfg = ep.pins[self.owner[k].1].cfg;
                let mut events = self.inputs[k].events.iter().enumerate();
                let is_late = |(i, f): (usize, &InEvent)| {
                    self.waits(ep, k, i, f, ep.s.t_acc) && !has_byte(applied, f, cfg)
                };
                cfg.uart_baud.is_some()
                    && (events.any(is_late) || several && !self.inputs[k].dropped.is_empty())
            };
            ep.s.t_acc < self.stop_ps && ep.inputs.iter().zip(&ep.applied).any(waits)
        })
    }

    /// Notices of the kept engine run for the inputs of this window: UART frames dropped,
    /// inputs sent late, UART bytes that no checkpoint took back.
    fn input_notices(&mut self, stops: &[Option<Stop>]) {
        for (inp, &(ei, pi)) in self.inputs.iter_mut().zip(&self.owner) {
            let name = format!("{}.{}", self.eps[ei].s.name, self.eps[ei].pins[pi].cfg.pin);
            for t in inp.dropped.drain(..) {
                self.notices.push(format!(
                    "cosim: {name}: UART frame at {t} s dropped (stop bit or parity wrong)"
                ));
            }
        }
        for (ep, stop) in self.eps.iter().zip(stops) {
            for &(pin, t) in stop.iter().flat_map(|s| &s.late) {
                let cfg = ep.pins[pin].cfg;
                let head = format!("cosim: {}.{}: input sent late", ep.s.name, cfg.pin);
                // One endpoint is late only by its own output events, also with checkpoint.
                let own = ep.checkpoint || self.eps.len() == 1;
                let why = if own && cfg.uart_baud.is_some() {
                    "an output event came inside its UART frame"
                } else {
                    "it lies before the time the endpoint has run to (no checkpoint)"
                };
                notice_once(
                    &mut self.notices,
                    &head,
                    &format!("at {} s: {why}", ps_to_s(t)),
                );
            }
            for (&k, applied) in ep.inputs.iter().zip(&ep.applied) {
                let cfg = ep.pins[self.owner[k].1].cfg;
                if cfg.uart_baud.is_none() {
                    continue;
                }
                for f in &self.inputs[k].events[self.settled[k]..] {
                    if same_frame(applied, f, cfg).is_some_and(|a| a.p != f.p) {
                        let pin = format!("{}.{}", ep.s.name, cfg.pin);
                        changed_frame(&mut self.notices, &pin, f.t);
                    }
                }
            }
        }
    }

    /// Notices for `sample` answers after `te` that no checkpoint took back, when the level of
    /// a pin changes at `te`.
    fn late_samples(&mut self, te: u64, stops: &[Option<Stop>]) {
        let mut all = stops.iter().flatten();
        if !all.any(|s| s.at == te && !s.events.is_empty()) {
            return;
        }
        for (ep, stop) in self.eps.iter().zip(stops) {
            for &(t, pin, _) in stop.iter().flat_map(|s| &s.samples) {
                if t > te {
                    let head = format!(
                        "cosim: {}.{}: sample answered before",
                        ep.s.name, ep.pins[pin].cfg.pin
                    );
                    let rest = format!("an output event at {} s (no checkpoint)", ps_to_s(te));
                    notice_once(&mut self.notices, &head, &rest);
                }
            }
        }
    }

    /// Endpoint `ei` back to its checkpoint at `at`, with the inputs `applied` then.
    fn restore_endpoint(
        &mut self,
        ei: usize,
        at: u64,
        applied: &[Vec<InEvent>],
    ) -> Result<(), CosimError> {
        self.eps[ei].s.restore(0, at)?;
        self.eps[ei].applied = applied.to_vec();
        Ok(())
    }

    /// Log the inputs applied in this window; `before`: the applied inputs per endpoint and
    /// input pin at its start.
    fn log_inputs(&mut self, before: &[Vec<Vec<InEvent>>]) {
        for k in 0..self.inputs.len() {
            let (ei, pi) = self.owner[k];
            let Some(slot) = self.eps[ei].inputs.iter().position(|&i| i == k) else {
                continue;
            };
            let ep = self.eps[ei].s.name.clone();
            let cfg = self.eps[ei].pins[pi].cfg;
            for i in before[ei][slot].len()..self.eps[ei].applied[slot].len() {
                let f = self.eps[ei].applied[slot][i];
                let (kind, value) = match f.p {
                    Payload::Level(l) => ("edge", serde_json::Value::from(u8::from(l))),
                    Payload::Byte(b) => ("uart", serde_json::json!([b])),
                };
                self.log_event(&ep, &cfg.pin, f.t, kind, value);
            }
        }
    }

    /// Inputs and `advance` of endpoint `ei` up to `grant`.
    fn grant(&mut self, ei: usize, grant: u64) -> Result<Stop, CosimError> {
        let (sent, late) = self.send_inputs(ei, grant)?;
        let samples = samples(&self.tr);
        let Ep { s, pins, .. } = &mut self.eps[ei];
        let mut answers = Vec::new();
        let mut volts = |t: u64, pin: &str| -> f64 {
            // The session has checked the pin.
            let k = pins.iter().position(|p| p.cfg.pin == pin).unwrap_or(0);
            let v = Self::volts_at(samples, pins[k].node, t);
            answers.push((t, k, v));
            v
        };
        let stop = s.advance(grant, &mut volts)?;
        // Inputs after the stop were discarded by the endpoint (DRAFT section 7) and are
        // sent again.
        for (slot, f) in sent.into_iter().filter(|(_, f)| f.t <= stop.at) {
            self.eps[ei].applied[slot].push(f);
        }
        Ok(Stop {
            at: stop.at,
            events: stop.events,
            samples: answers,
            late,
        })
    }

    /// Send the input events of endpoint `ei` up to `until` that it has not got. Events
    /// before its `t_acc` go out at `t_acc` (late); a level it already has is corrected
    /// first. Returns the events sent, with the index of their input, and the late ones.
    fn send_inputs(&mut self, ei: usize, until: u64) -> Result<Sent, CosimError> {
        let t_acc = self.eps[ei].s.t_acc;
        let mut sent = Vec::new();
        let mut late = Vec::new();
        for slot in 0..self.eps[ei].inputs.len() {
            let k = self.eps[ei].inputs[slot];
            let pi = self.owner[k].1;
            let cfg = self.eps[ei].pins[pi].cfg;
            let events = &self.inputs[k].events;
            let applied = &self.eps[ei].applied[slot];
            let first = if cfg.uart_baud.is_some() {
                // One byte per frame.
                events.partition_point(|f| has_byte(applied, f, cfg))
            } else {
                // Resync after a difference that no restore fixed.
                if !same_start(applied, events) {
                    let have = last_level(applied);
                    let keep: Vec<InEvent> =
                        events.iter().copied().filter(|f| f.t <= t_acc).collect();
                    let want = last_level(&keep);
                    if have != want {
                        self.eps[ei].s.input_edge(t_acc, &cfg.pin, want)?;
                        late.push((pi, t_acc));
                    }
                    self.eps[ei].applied[slot] = keep;
                }
                self.eps[ei].applied[slot].len()
            };
            for i in first..self.inputs[k].events.len() {
                let f = self.inputs[k].events[i];
                if f.t > until || self.waits(&self.eps[ei], k, i, &f, t_acc) {
                    break;
                }
                if f.t < t_acc {
                    late.push((pi, t_acc));
                }
                let t = f.t.max(t_acc);
                match f.p {
                    Payload::Level(l) => self.eps[ei].s.input_edge(t, &cfg.pin, l)?,
                    Payload::Byte(b) => self.eps[ei].s.input_uart(&Uart {
                        t,
                        pin: cfg.pin.clone(),
                        baud: cfg.uart_baud.unwrap_or(1),
                        format: cfg.uart_format,
                        data: vec![b],
                    })?,
                }
                sent.push((slot, f));
            }
        }
        Ok((sent, late))
    }

    /// Set an output event of endpoint `ei` as drive segment and log it.
    fn apply_output(&mut self, ei: usize, m: &Incoming) -> Result<(), CosimError> {
        let ep = self.eps[ei].s.name.clone();
        let driver = |pins: &[Pin<'_>], name: &str| {
            pins.iter()
                .find(|p| p.cfg.pin == name)
                .and_then(|p| p.driver)
        };
        let mut segs: Vec<(usize, DriveSegment)> = Vec::new();
        let mut pair = None;
        match m {
            Incoming::Edge { t, pin, level } => {
                if let Some(d) = driver(&self.eps[ei].pins, pin) {
                    segs.push((d, DriveSegment::level(*t, *level)));
                }
                self.log_event(&ep, pin, *t, "edge", u8::from(*level).into());
            }
            Incoming::Pwm(p) => {
                let main = driver(&self.eps[ei].pins, &p.pin);
                let comp = p.pin_n.as_ref();
                let comp = comp.and_then(|n| driver(&self.eps[ei].pins, n));
                if let (Some(m), Some(c)) = (main, comp) {
                    let before = self.pwm.iter().find_map(|(pins, run)| {
                        if *pins == [m, c] {
                            Some(run.clone())
                        } else {
                            (*pins == [c, m]).then(|| run.swapped())
                        }
                    });
                    if let Some(run) = PwmRun::next(p, before.as_ref()) {
                        for (d, list) in [m, c].into_iter().zip(&run.segs) {
                            segs.extend(list.iter().map(|s| (d, s.clone())));
                        }
                        pair = Some(([m, c], run));
                    }
                } else if let Some(d) = main {
                    segs.push((d, pwm_segments(p).0));
                }
                let mut v = serde_json::json!({
                    "channel": p.channel,
                    "period_ps": p.period_ps,
                    "high_ps": p.high_ps,
                    "polarity": if p.active_high { "high" } else { "low" },
                });
                if let Some(n) = &p.pin_n {
                    v["pin_n"] = n.as_str().into();
                }
                if p.dead_ps != 0 {
                    v["dead_ps"] = p.dead_ps.into();
                }
                self.log_event(&ep, &p.pin, p.t, "pwm", v);
            }
            Incoming::Pulses(p) => {
                if let Some(d) = driver(&self.eps[ei].pins, &p.pin) {
                    segs.push((d, pulses_segment(p)));
                }
                let items: Vec<serde_json::Value> = p
                    .items
                    .iter()
                    .map(|&(l, d)| serde_json::json!([u8::from(l), d]))
                    .collect();
                self.log_event(
                    &ep,
                    &p.pin,
                    p.t,
                    "pulses",
                    serde_json::json!({"channel": p.channel, "items": items, "idle": u8::from(p.idle)}),
                );
            }
            Incoming::Uart(u) => {
                if let Some(d) = driver(&self.eps[ei].pins, &u.pin) {
                    segs.push((d, uart_segment(u)));
                }
                self.log_event(&ep, &u.pin, u.t, "uart", serde_json::json!(u.data));
            }
            Incoming::Power {
                t,
                domain,
                state,
                clock_hz,
            } => {
                if let (Some(p), Some(part)) = (self.power.as_mut(), self.parts[ei]) {
                    let pair = (domain.as_str(), state.as_str());
                    let notice = p.change(&mut self.tr, part, *t, pair, *clock_hz)?;
                    self.notices.extend(notice);
                }
                let mut v = serde_json::json!({ "state": state });
                if let Some(hz) = clock_hz {
                    v["clock_hz"] = (*hz).into();
                }
                self.log_event(&ep, domain, *t, "power", v);
            }
            Incoming::Analog { t, pin, volts } => {
                if let Some(d) = driver(&self.eps[ei].pins, pin) {
                    let segment = AnalogSegment {
                        start_ps: *t,
                        volts: *volts,
                    };
                    self.tr.analog(d, segment).map_err(|e| sim_error(&e))?;
                }
                let mut v = serde_json::json!({ "on": volts.is_some() });
                if let Some(volts) = volts {
                    v["volts"] = (*volts).into();
                }
                self.log_event(&ep, pin, *t, "analog", v);
            }
            _ => {}
        }
        // Any other output on one of its pins ends a running `pwm` pair.
        self.pwm
            .retain(|(pins, _)| !segs.iter().any(|(d, _)| pins.contains(d)));
        self.pwm.extend(pair);
        for (d, seg) in segs {
            self.tr.drive(d, seg).map_err(|e| sim_error(&e))?;
        }
        Ok(())
    }
}

/// Run a co-simulation: check and connect the pins, open every endpoint, run the time
/// loop, end every session with `bye`.
///
/// `events`: `--events` sink, one JSON line per pin event; flushed at the end of the run.
/// Its errors are in [`Outcome::events_error`].
#[must_use]
pub fn run(
    circuit: &mut Circuit,
    settings: &Settings,
    cfg: &Config,
    version: &str,
    events: Option<&mut dyn Write>,
) -> Outcome {
    run_with_power(circuit, settings, cfg, version, events, None)
}

/// [`run`] with supply currents that follow the `power` messages.
#[must_use]
pub fn run_with_power(
    circuit: &mut Circuit,
    settings: &Settings,
    cfg: &Config,
    version: &str,
    events: Option<&mut dyn Write>,
    power: Option<&mut dyn Power>,
) -> Outcome {
    let begin = Instant::now();
    let fail = |e: CosimError| Outcome {
        result: SimResult::default(),
        stopped_at: None,
        error: Some(e),
        notices: Vec::new(),
        events_error: None,
        log: Vec::new(),
        times: Times::default(),
    };
    let resolved = match connect_pins(circuit, cfg) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let mut sessions = Vec::new();
    for e in &cfg.endpoints {
        match Session::open(e, version) {
            Ok(s) => sessions.push(s),
            Err(err) => {
                let mut log = Vec::new();
                for mut s in sessions {
                    s.bye_done();
                    log.append(&mut s.log);
                }
                let mut o = fail(err);
                o.log = log;
                return o;
            }
        }
    }
    let circuit: &Circuit = circuit;
    let parts = cfg.endpoints.iter().map(|e| e.part.as_deref()).collect();
    let eps: Vec<Ep<'_>> = sessions
        .into_iter()
        .zip(&cfg.endpoints)
        .zip(resolved)
        .map(|((s, e), r)| Ep {
            s,
            pins: e
                .pins
                .iter()
                .zip(r)
                .map(|(cfg, (node, driver))| Pin { cfg, node, driver })
                .collect(),
            inputs: Vec::new(),
            applied: Vec::new(),
            checkpoint: false,
        })
        .collect();
    let (tr, eps, (notices, events_error), solver, r) =
        run_loop(circuit, settings, eps, events, power, parts);
    let accepted = eps.iter().map(|e| e.s.t_acc).min().unwrap_or(0);
    let mut log = Vec::new();
    let mut emulator = Duration::ZERO;
    for mut e in eps {
        e.s.bye_done();
        emulator += e.s.waited();
        log.append(&mut e.s.log);
    }
    let mut result = tr.into_result().unwrap_or_default();
    let error = r.err();
    // Without an error the samples end at the stop time.
    let stopped_at = error.as_ref().map(|_| ps_to_s(accepted));
    if let Some(t) = stopped_at {
        result.samples.retain(|s| s.time <= t);
    }
    Outcome {
        result,
        stopped_at,
        error,
        notices,
        events_error,
        log,
        times: Times {
            total: begin.elapsed(),
            solver,
            emulator,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{lost_level, InEvent, Payload};

    fn level(t: u64, l: bool) -> InEvent {
        InEvent {
            t,
            p: Payload::Level(l),
        }
    }

    #[test]
    fn lost_level_of_a_partly_applied_pin_is_the_next_event() {
        let events = [level(1, true), level(2, false), level(3, true)];
        assert_eq!(lost_level(&events[..1], &events), Some(&events[1]));
        assert_eq!(lost_level(&[], &events), Some(&events[0]));
        assert_eq!(lost_level(&events, &events), None);
    }

    #[test]
    fn lost_level_after_a_resync_is_the_last_event_only_when_the_level_differs() {
        let events = [level(1, true), level(2, false), level(3, true)];
        let resynced = [level(2, false)];
        assert_eq!(lost_level(&resynced, &events), Some(&events[2]));
        assert_eq!(lost_level(&resynced, &events[..2]), None);
        // Other start times, same payloads: the same start.
        assert_eq!(lost_level(&[level(9, true)], &events), Some(&events[1]));
    }
}

#[cfg(test)]
mod helper_tests {
    use super::*;

    fn byte(t: u64) -> InEvent {
        InEvent {
            t,
            p: Payload::Byte(0x55),
        }
    }

    /// 8N1 at 10 kBd: 10 bits of 100 us = 1 ms per frame, half a frame 500 us.
    fn uart_pin() -> PinConfig {
        PinConfig {
            pin: "RX".into(),
            net: "rx".into(),
            mode: Mode::In,
            v_low: 0.0,
            v_high: 0.0,
            r_out: 0.0,
            t_edge: 0.0,
            threshold_low: 1.0,
            threshold_high: 2.0,
            uart_baud: Some(10_000),
            uart_format: crate::protocol::UartFormat::N1,
            line: 1,
        }
    }

    #[test]
    fn seconds_become_picoseconds_without_going_negative() {
        // 1.2 ps: up to 2, nearest 1.
        assert_eq!((ps_ceil(1.2e-12), ps_round(1.2e-12)), (2, 1));
        // 2^-20 s is exact in binary: 953674.31640625 ps.
        let t = 1.0 / 1_048_576.0;
        assert_eq!((ps_ceil(t), ps_round(t)), (953_675, 953_674));
        assert_eq!((ps_ceil(-1.0), ps_round(-1.0)), (0, 0));
    }

    #[test]
    fn two_bytes_within_half_a_frame_are_the_same_byte() {
        const HALF: u64 = 500_000_000;
        let cfg = uart_pin();
        assert_eq!(half_frame(&cfg), HALF);
        let events = [byte(2_000_000_000), byte(4_000_000_000)];
        let a = byte(2_000_000_000 + HALF);
        assert_eq!(same_frame(&events, &a, &cfg), Some(&events[0]));
        let early = byte(2_000_000_000 - HALF);
        assert_eq!(same_frame(&events, &early, &cfg), Some(&events[0]));
        for t in [2_000_000_001 + HALF, 1_999_999_999 - HALF] {
            assert_eq!(same_frame(&events, &byte(t), &cfg), None, "{t}");
        }
    }

    #[test]
    fn the_endpoint_has_a_byte_up_to_half_a_frame_after_its_last_one() {
        let cfg = uart_pin();
        let applied = [byte(1_000_000_000)];
        assert!(has_byte(&applied, &byte(1_500_000_000), &cfg));
        assert!(!has_byte(&applied, &byte(1_500_000_001), &cfg));
        assert!(!has_byte(&[], &byte(0), &cfg));
    }

    #[test]
    fn the_last_level_skips_bytes_and_starts_low() {
        let level = |t, l| InEvent {
            t,
            p: Payload::Level(l),
        };
        assert!(!last_level(&[]));
        assert!(!last_level(&[byte(1)]));
        assert!(last_level(&[level(1, false), level(2, true), byte(3)]));
        assert!(!last_level(&[level(1, true), level(2, false)]));
    }

    #[test]
    fn a_notice_is_given_once_per_head() {
        let mut n = Vec::new();
        notice_once(&mut n, "a", "at 1 s");
        notice_once(&mut n, "a", "at 2 s");
        notice_once(&mut n, "b", "at 3 s");
        assert_eq!(n, ["a at 1 s", "b at 3 s"]);
    }

    #[test]
    fn a_net_is_found_without_regard_to_case() {
        let mut c = Circuit::new();
        let out = c.node("Out");
        assert_eq!(find_net(&c, "out"), Some(out));
        assert_eq!(find_net(&c, "ou"), None);
    }

    #[test]
    fn two_nets_that_differ_in_case_need_the_exact_name() {
        let mut c = Circuit::new();
        let (mixed, upper) = (c.node("Out"), c.node("OUT"));
        assert_eq!(find_net(&c, "Out"), Some(mixed));
        assert_eq!(find_net(&c, "OUT"), Some(upper));
        assert_eq!(find_net(&c, "out"), None);
    }

    #[test]
    fn a_sampled_voltage_is_linear_between_the_samples() {
        let s = |time, v| Sample {
            time,
            volts: vec![0.0, v],
            amps: Vec::new(),
        };
        let run = [s(1e-6, 1.0), s(3e-6, 5.0)];
        let at = |t| Loop::volts_at(&run, 1, t);
        // Half way: (1 + 5) / 2; a quarter: 1 + 4 / 4.
        assert!((at(2_000_000) - 3.0).abs() < 1e-9);
        assert!((at(1_500_000) - 2.0).abs() < 1e-9);
        // Outside of the samples the end values hold.
        assert_eq!((at(0), at(9_000_000)), (1.0, 5.0));
        assert_eq!(Loop::volts_at(&run, 7, 2_000_000), 0.0);
        assert_eq!(Loop::volts_at(&[], 1, 0), 0.0);
    }
}
