// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Supply current per power state of a part (LoHuWiKa#106, library/SPEC.md section 13.5).
//!
//! Every domain of an instance has its own load driver: a change of the CPU state does not
//! move the peaks of the radio. The sum is the current column `i(<instance>)`.

use std::fmt;

use crate::pins::{End, Pins};
use lohuwika_core::sim::circuit::{
    ps_to_s, Circuit, LoadPeak, LoadSegment, PeakShape, SimResult, Terminal, Transient, Waveform,
};
use lohuwika_libformat::part::def::{PeakDef, PowerDef, PowerStateDef};

/// Time in which the current changes to that of a new state, in seconds.
const EDGE: f64 = 10e-9;

/// One instance before it is built.
#[derive(Debug, Clone)]
pub(crate) struct PowerPlan {
    /// Flattened instance name.
    pub name: String,
    /// Nets of `nodes` and the data, with `[power]`.
    pub supply: Option<([End; 2], PowerDef)>,
}

/// One state of a domain.
#[derive(Debug, Clone, PartialEq)]
struct State {
    def: PowerStateDef,
    peaks: Vec<LoadPeak>,
}

/// One change of a domain.
#[derive(Debug, Clone, PartialEq)]
struct Change {
    state: usize,
    current: LoadSegment,
}

/// Part of a chip with its own state.
#[derive(Debug, Clone, PartialEq)]
struct Domain {
    name: String,
    driver: usize,
    states: Vec<State>,
    /// Clock in Hz from the last message that gave one.
    clock: Option<f64>,
    /// States so far, starts not falling; the first one at 0.
    log: Vec<Change>,
}

/// Supply current of one instance; without `[power]` only its name.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerPart {
    name: String,
    nets: [String; 2],
    domains: Vec<Domain>,
}

/// Answer of [`PowerPart::set`].
#[derive(Debug, Clone, PartialEq)]
pub enum PowerChange {
    /// Pair of domain and state without data: the current stays.
    Unknown,
    /// Same state and current as before.
    Same,
    /// New current of a load driver, for [`Transient::load`].
    Load(usize, LoadSegment),
}

/// Time and energy of one state in a run.
#[derive(Debug, Clone, PartialEq)]
pub struct StateUse {
    /// Instance name.
    pub part: String,
    pub domain: String,
    pub state: String,
    /// Time in the state in s.
    pub seconds: f64,
    /// Energy from the supply pins into this domain in J.
    pub joules: f64,
}

/// Seconds as whole picoseconds.
fn ps(t: f64) -> u64 {
    (t * 1e12).round() as u64
}

fn peak(p: &PeakDef) -> LoadPeak {
    LoadPeak {
        shape: match p.shape.as_str() {
            "pulse" => PeakShape::Pulse,
            "burst" => PeakShape::Burst(p.count),
            _ => PeakShape::Triangle,
        },
        amps: p.amps,
        width_ps: ps(p.width),
        // Rounding must not make the period shorter than the peak.
        period_ps: p.rate.map(|r| ps(1.0 / r).max(ps(p.width))),
    }
}

impl Domain {
    fn segment(&self, t: u64, state: usize) -> LoadSegment {
        let s = &self.states[state];
        let clock = self.clock.or(s.def.clock_hz).unwrap_or(0.0);
        LoadSegment {
            start_ps: t,
            amps: s.def.amps + s.def.amps_per_mhz * clock / 1e6,
            peaks: s.peaks.clone(),
        }
    }
}

impl PowerPart {
    /// Add the instance to `circuit`: one load driver per domain, one for the peaks that are
    /// always there.
    pub(crate) fn build(
        plan: &PowerPlan,
        circuit: &mut Circuit,
        pins: &mut Pins,
    ) -> lohuwika_core::Result<Self> {
        let Some((nets, def)) = &plan.supply else {
            return Ok(Self {
                name: plan.name.clone(),
                nets: Default::default(),
                domains: Vec::new(),
            });
        };
        let [(supply, supply_pin), (ground, ground_pin)] = nets;
        let inner = format!("#({}.supply)", plan.name);
        let probe = format!("i({})", plan.name);
        circuit.voltage(supply, &inner, Waveform::default(), &probe)?;
        pins.tap(*supply_pin, circuit.devices() - 1, Terminal::A);
        let mut load = |segment: LoadSegment| {
            let driver = circuit.load_driver(&inner, ground, segment, EDGE);
            pins.tap(*ground_pin, circuit.devices() - 1, Terminal::B);
            driver
        };
        let peaks = |domain: Option<(&str, &str)>| -> Vec<LoadPeak> {
            let of = |p: &&PeakDef| p.state.as_ref().map(|(d, s)| (&**d, &**s)) == domain;
            def.peaks.iter().filter(of).map(peak).collect()
        };
        let always = peaks(None);
        if !always.is_empty() {
            let first = LoadSegment {
                start_ps: 0,
                amps: 0.0,
                peaks: always,
            };
            load(first)?;
        }
        let mut domains: Vec<Domain> = Vec::new();
        for s in &def.states {
            let k = match domains.iter().position(|d| d.name == s.domain) {
                Some(k) => k,
                None => {
                    domains.push(Domain {
                        name: s.domain.clone(),
                        driver: 0,
                        states: Vec::new(),
                        clock: None,
                        log: Vec::new(),
                    });
                    domains.len() - 1
                }
            };
            domains[k].states.push(State {
                def: s.clone(),
                peaks: peaks(Some((&s.domain, &s.state))),
            });
        }
        for d in &mut domains {
            let state = d.states.iter().position(|s| s.def.default).unwrap_or(0);
            let current = d.segment(0, state);
            d.driver = load(current.clone())?;
            d.log.push(Change { state, current });
        }
        Ok(Self {
            name: plan.name.clone(),
            nets: [supply.clone(), ground.clone()],
            domains,
        })
    }

    /// Instance name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the part has `[[power_states]]`.
    #[must_use]
    pub fn has_states(&self) -> bool {
        !self.domains.is_empty()
    }

    /// Domain `domain` is in `state` from `t` ps on, with `clock_hz` if given; else the last
    /// clock given counts, then that of the part data. Times of one domain must not fall.
    pub fn set(&mut self, t: u64, domain: &str, state: &str, clock_hz: Option<f64>) -> PowerChange {
        let Some(d) = self.domains.iter_mut().find(|d| d.name == domain) else {
            return PowerChange::Unknown;
        };
        let Some(state) = d.states.iter().position(|s| s.def.state == state) else {
            return PowerChange::Unknown;
        };
        d.clock = clock_hz.or(d.clock);
        let current = d.segment(t, state);
        if let Some(last) = d.log.last() {
            if last.state == state && last.current.amps == current.amps {
                return PowerChange::Same;
            }
        }
        d.log.push(Change {
            state,
            current: current.clone(),
        });
        PowerChange::Load(d.driver, current)
    }

    /// Time and energy per state over the samples of `r` (as the solver gave them), states
    /// in the order of the part file. The change to a new current counts as a step.
    #[must_use]
    pub fn usage(&self, r: &SimResult) -> Vec<StateUse> {
        let at = |net: &str| r.nodes.iter().position(|n| n.eq_ignore_ascii_case(net));
        let nodes = [at(&self.nets[0]), at(&self.nets[1])];
        let volts = |k: usize| {
            let v = |n: Option<usize>| n.map_or(0.0, |n| r.samples[k].volts[n]);
            v(nodes[0]) - v(nodes[1])
        };
        let end = r.samples.last().map_or(0.0, |s| s.time);
        let mut out = Vec::new();
        for d in &self.domains {
            let mut sum = vec![(0.0, 0.0); d.states.len()];
            for (i, c) in d.log.iter().enumerate() {
                let from = ps_to_s(c.current.start_ps).min(end);
                let next = d.log.get(i + 1);
                let to = next.map_or(end, |n| ps_to_s(n.current.start_ps).min(end));
                let (seconds, joules) = &mut sum[c.state];
                *seconds += to - from;
                let first = r.samples.partition_point(|s| s.time <= from).max(1);
                for k in first..r.samples.len() {
                    let (t0, t1) = (r.samples[k - 1].time, r.samples[k].time);
                    if t0 >= to {
                        break;
                    }
                    let (a, b) = (t0.max(from), t1.min(to));
                    // Trapezoid of the power; every corner of the current is a sample.
                    let watts = |t: f64| {
                        let x = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
                        (volts(k - 1) * (1.0 - x) + volts(k) * x) * c.current.at(t)
                    };
                    *joules += (b - a) * (watts(a) + watts(b)) / 2.0;
                }
            }
            for (s, (seconds, joules)) in d.states.iter().zip(sum) {
                out.push(StateUse {
                    part: self.name.clone(),
                    domain: d.name.clone(),
                    state: s.def.state.clone(),
                    seconds,
                    joules,
                });
            }
        }
        out
    }
}

/// One line of a power stimulus file.
#[derive(Debug, Clone, PartialEq)]
pub struct PowerEvent {
    /// Line in the file.
    pub line: usize,
    pub t_ps: u64,
    /// Instance name, lower case.
    pub part: String,
    pub domain: String,
    pub state: String,
    pub clock_hz: Option<f64>,
}

/// Error of a power stimulus file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StimulusError {
    /// `E1400` (times) or `E1401` (anything else).
    pub code: &'static str,
    pub message: String,
}

impl fmt::Display for StimulusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for StimulusError {}

/// Header of a power stimulus file.
const HEADER: &str = "time_s,part,domain,state,clock_hz";

/// Read a power stimulus file: CSV with the header `time_s,part,domain,state,clock_hz`,
/// `clock_hz` may be empty; `#` starts a comment line. Times must not fall.
///
/// ```
/// use lohuwika_spice::parts::power::parse_stimulus;
/// let text = "time_s,part,domain,state,clock_hz\n0.01,XU1,cpu,light_sleep,\n";
/// let events = parse_stimulus(text).unwrap();
/// assert_eq!((events[0].t_ps, events[0].part.as_str()), (10_000_000_000, "xu1"));
/// assert!(parse_stimulus("0.01,XU1,cpu,light_sleep,\n").is_err());
/// ```
///
/// # Errors
/// `E1400: power stimulus times must rise (line <n>)`, or `E1401` with the problem and line.
pub fn parse_stimulus(text: &str) -> Result<Vec<PowerEvent>, StimulusError> {
    let bad = |line: usize, problem: String| StimulusError {
        code: "E1401",
        message: format!("power stimulus: {problem} (line {line})"),
    };
    let mut events: Vec<PowerEvent> = Vec::new();
    let mut header = false;
    for (i, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let (line, row) = (i + 1, raw.trim());
        if row.is_empty() || row.starts_with('#') {
            continue;
        }
        let cells: Vec<&str> = row.split(',').map(str::trim).collect();
        if !header {
            if cells.join(",") != HEADER {
                return Err(bad(line, format!("the first line must be '{HEADER}'")));
            }
            header = true;
            continue;
        }
        let [time, part, domain, state, clock] = cells[..] else {
            return Err(bad(
                line,
                format!("expected 5 cells, found {}", cells.len()),
            ));
        };
        if [part, domain, state].contains(&"") {
            return Err(bad(
                line,
                "part, domain and state must not be empty".to_owned(),
            ));
        }
        let number = |what: &str, s: &str| match s.parse::<f64>() {
            Ok(v) if v.is_finite() && v >= 0.0 => Ok(v),
            _ => Err(bad(line, format!("{what} '{s}' is no number from 0 on"))),
        };
        let t_ps = ps(number("time_s", time)?);
        let clock_hz = match clock {
            "" => None,
            s => Some(number("clock_hz", s)?),
        };
        if events.last().is_some_and(|e| t_ps < e.t_ps) {
            return Err(StimulusError {
                code: "E1400",
                message: format!("power stimulus times must rise (line {line})"),
            });
        }
        events.push(PowerEvent {
            line,
            t_ps,
            part: part.to_ascii_lowercase(),
            domain: domain.to_owned(),
            state: state.to_owned(),
            clock_hz,
        });
    }
    if header {
        Ok(events)
    } else {
        Err(bad(1, format!("the first line must be '{HEADER}'")))
    }
}

/// What drives the states of a run: a stimulus file, and through [`Power`](PowerRun::change)
/// the messages of the firmware.
#[derive(Debug)]
pub struct PowerRun<'a> {
    pub parts: &'a mut [PowerPart],
    pub events: &'a [PowerEvent],
    pub notices: Vec<String>,
}

impl PowerRun<'_> {
    /// Play the stimulus file into the started run `tr`.
    ///
    /// # Errors
    /// As [`play_stimulus`].
    pub fn start(&mut self, tr: &mut Transient<'_>, stop: f64) -> Result<(), StimulusError> {
        self.notices = play_stimulus(self.parts, self.events, tr, stop)?;
        Ok(())
    }

    /// Message of the firmware for `part`; returns a new notice, if any. A domain in the
    /// stimulus file follows the file only.
    ///
    /// # Errors
    /// Current the engine refuses.
    pub fn change(
        &mut self,
        tr: &mut Transient<'_>,
        part: &str,
        t: u64,
        (domain, state): (&str, &str),
        clock_hz: Option<f64>,
    ) -> lohuwika_core::Result<Option<String>> {
        let Some(p) = self.parts.iter_mut().find(|p| p.name == part) else {
            return Ok(None);
        };
        let from_file = |e: &PowerEvent| e.part == part && e.domain == domain;
        let notice = if self.events.iter().any(from_file) {
            format!(
                "{part}: power domain '{domain}' follows the stimulus file; power messages ignored"
            )
        } else {
            match apply(p, tr, t, (domain, state), clock_hz)? {
                Some(notice) => notice,
                None => return Ok(None),
            }
        };
        Ok(push_new(&mut self.notices, notice))
    }
}

/// Put `events` up to the end `stop` (seconds) into the schedules of the started run `tr`.
/// Returns the notices: one per unknown pair of domain and state, one per part without
/// `[[power_states]]`.
///
/// # Errors
/// E1401 for a part that the netlist does not have; a segment the engine refuses (E1401).
pub fn play_stimulus(
    parts: &mut [PowerPart],
    events: &[PowerEvent],
    tr: &mut Transient<'_>,
    stop: f64,
) -> Result<Vec<String>, StimulusError> {
    let mut notices: Vec<String> = Vec::new();
    for e in events {
        let error = |problem: String| StimulusError {
            code: "E1401",
            message: format!("power stimulus: {problem} (line {})", e.line),
        };
        let Some(p) = parts.iter_mut().find(|p| p.name == e.part) else {
            return Err(error(format!(
                "no library part '{}' in the netlist",
                e.part
            )));
        };
        if ps_to_s(e.t_ps) >= stop {
            continue;
        }
        let applied = apply(p, tr, e.t_ps, (&e.domain, &e.state), e.clock_hz);
        if let Some(notice) = applied.map_err(|e| error(e.message().to_owned()))? {
            push_new(&mut notices, notice);
        }
    }
    Ok(notices)
}

/// Set the pair of `p` at `t` (picoseconds) and load a new current into `tr`.
/// Returns the notice for a pair without part data.
fn apply(
    p: &mut PowerPart,
    tr: &mut Transient<'_>,
    t: u64,
    (domain, state): (&str, &str),
    clock_hz: Option<f64>,
) -> lohuwika_core::Result<Option<String>> {
    match p.set(t, domain, state, clock_hz) {
        PowerChange::Same => Ok(None),
        PowerChange::Load(driver, segment) => tr.load(driver, segment).map(|()| None),
        PowerChange::Unknown => Ok(Some(unknown_notice(p, domain, state))),
    }
}

/// Add `notice` to `notices` once. Returns it when it is new.
fn push_new(notices: &mut Vec<String>, notice: String) -> Option<String> {
    if notices.contains(&notice) {
        return None;
    }
    notices.push(notice.clone());
    Some(notice)
}

/// Notice for a pair that `part` has no data for.
#[must_use]
pub fn unknown_notice(part: &PowerPart, domain: &str, state: &str) -> String {
    let name = part.name();
    if part.has_states() {
        format!("{name}: power state '{domain}/{state}' not in part data; current unchanged")
    } else {
        format!("{name}: no power_states in part data; power message ignored")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(states: Vec<State>) -> PowerPart {
        let first = Change {
            state: 0,
            current: LoadSegment {
                start_ps: 0,
                amps: 0.01,
                peaks: Vec::new(),
            },
        };
        PowerPart {
            name: "x1".to_owned(),
            nets: Default::default(),
            domains: vec![Domain {
                name: "cpu".to_owned(),
                driver: 3,
                states,
                clock: None,
                log: vec![first],
            }],
        }
    }

    fn state(name: &str, amps: f64, per_mhz: f64) -> State {
        State {
            def: PowerStateDef {
                domain: "cpu".to_owned(),
                state: name.to_owned(),
                amps,
                amps_per_mhz: per_mhz,
                clock_hz: Some(10e6),
                default: false,
            },
            peaks: Vec::new(),
        }
    }

    fn amps(change: PowerChange) -> f64 {
        match change {
            PowerChange::Load(3, s) => s.amps,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_current_follows_the_last_clock_given() {
        let mut p = part(vec![state("idle", 0.01, 0.0), state("run", 0.01, 0.001)]);
        // Clock of the part data: 0.01 A + 0.001 A/MHz * 10 MHz.
        assert!((amps(p.set(1, "cpu", "run", None)) - 0.02).abs() < 1e-15);
        assert!((amps(p.set(2, "cpu", "run", Some(80e6))) - 0.09).abs() < 1e-15);
        // Away and back: the 80 MHz stay.
        assert_eq!(amps(p.set(3, "cpu", "idle", None)), 0.01);
        assert!((amps(p.set(4, "cpu", "run", None)) - 0.09).abs() < 1e-15);
    }

    #[test]
    fn a_repeated_or_unknown_pair_changes_nothing() {
        let mut p = part(vec![state("idle", 0.01, 0.0)]);
        let before = p.clone();
        assert_eq!(p.set(5, "cpu", "idle", None), PowerChange::Same);
        assert_eq!(p.set(5, "radio", "idle", None), PowerChange::Unknown);
        assert_eq!(p.set(5, "cpu", "sleep", None), PowerChange::Unknown);
        assert_eq!(p, before);
    }

    #[test]
    fn a_notice_names_the_pair_or_the_missing_data_once() {
        assert_eq!(
            unknown_notice(&part(Vec::new()), "cpu", "run"),
            "x1: power state 'cpu/run' not in part data; current unchanged"
        );
        let mut none = part(Vec::new());
        none.domains.clear();
        let text = unknown_notice(&none, "cpu", "run");
        assert_eq!(
            text,
            "x1: no power_states in part data; power message ignored"
        );
        let mut notices = Vec::new();
        assert_eq!(push_new(&mut notices, text.clone()), Some(text.clone()));
        assert_eq!(push_new(&mut notices, text), None);
        assert_eq!(notices.len(), 1);
    }

    #[test]
    fn a_peak_period_is_never_shorter_than_the_peak() {
        let def = |shape: &str, rate| PeakDef {
            state: None,
            shape: shape.to_owned(),
            amps: 1.0,
            width: 1e-3,
            rate,
            count: 4,
        };
        // 100 Hz is 10 ms; 2 kHz would be 0.5 ms, under the width of 1 ms.
        assert_eq!(
            peak(&def("pulse", Some(100.0))).period_ps,
            Some(10_000_000_000)
        );
        assert_eq!(
            peak(&def("pulse", Some(2000.0))).period_ps,
            Some(1_000_000_000)
        );
        assert_eq!(peak(&def("pulse", None)).period_ps, None);
        assert_eq!(peak(&def("burst", None)).shape, PeakShape::Burst(4));
        assert_eq!(peak(&def("triangle", None)).shape, PeakShape::Triangle);
    }

    #[test]
    fn a_stimulus_file_may_have_a_mark_comments_and_equal_times() {
        let text =
            "\u{feff}# c\n\n time_s , part,domain,state,clock_hz\n1,X1,a,b,8e6\n# c\n1,x2,a,b,\n";
        let events = parse_stimulus(text).expect("valid");
        assert_eq!((events[0].line, events[0].clock_hz), (4, Some(8e6)));
        assert_eq!((events[1].line, events[1].t_ps), (6, 1_000_000_000_000));
    }

    #[test]
    fn a_stimulus_file_without_the_header_or_with_no_number_is_refused() {
        let head = "the first line must be 'time_s,part,domain,state,clock_hz'";
        for (text, problem) in [
            ("", format!("{head} (line 1)")),
            ("# c\n", format!("{head} (line 1)")),
            ("# c\ntime,part\n", format!("{head} (line 2)")),
            (
                "time_s,part,domain,state,clock_hz\ninf,a,b,c,\n",
                "time_s 'inf' is no number from 0 on (line 2)".to_owned(),
            ),
            (
                "time_s,part,domain,state,clock_hz\n-1,a,b,c,\n",
                "time_s '-1' is no number from 0 on (line 2)".to_owned(),
            ),
        ] {
            let e = parse_stimulus(text).expect_err(text);
            assert_eq!(
                (e.code, e.message),
                ("E1401", format!("power stimulus: {problem}")),
                "{text:?}"
            );
        }
    }
}
