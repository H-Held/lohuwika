// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! State machines next to the analog solution (LoHuWiKa#229).
//!
//! A machine reads the solution at accepted time points only. What it keeps (state, time of
//! entry, input levels, variables) lies in slots of the solver state. A slot is constant during
//! a step, so it is a control of a behavioural source like the time: no Newton iteration sees a
//! jump. Snapshots restore slots with the rest of the solver state.
//!
//! The time loop ([`super::transient`]) lands on timeouts ([`next_timeout`]) and on input
//! thresholds ([`Search`]), then lets the machines change state ([`Chain`]).

use super::device::{Behaviour, Term};
use super::transient::{smax, smin, Controls};
use super::Circuit;
use crate::error::{invalid, Error, Result};

/// Transitions of one machine at one time point; more is an endless loop (E0234).
const MAX_TRANSITIONS: u32 = 1000;
/// Control names of slots: `#S<n>`.
const SLOT_CONTROL: &str = "#S";

/// Function of control values: net potentials, `#I<n>` currents, slots,
/// [`TIME_CONTROL`](super::TIME_CONTROL).
pub struct MachineFn {
    controls: Vec<String>,
    value: Behaviour,
}

impl MachineFn {
    /// `value` of `controls`.
    #[must_use]
    pub fn new(controls: &[&str], value: Behaviour) -> Self {
        Self {
            controls: controls.iter().map(|&c| c.to_owned()).collect(),
            value,
        }
    }

    /// The same value always.
    #[must_use]
    pub fn constant(value: f64) -> Self {
        Self::new(&[], Box::new(move |_| value))
    }
}

/// Logic input with hysteresis: 1 from `value >= high` on, 0 from `value <= low` on.
pub struct MachineInput {
    /// Compared value.
    pub value: MachineFn,
    /// Rising threshold.
    pub high: MachineFn,
    /// Falling threshold.
    pub low: MachineFn,
}

/// `variable = value`.
pub struct MachineAction {
    /// Number of the variable.
    pub variable: usize,
    /// New value.
    pub value: MachineFn,
}

/// One state.
#[derive(Default)]
pub struct MachineState {
    /// Run when the state is entered.
    pub on_enter: Vec<MachineAction>,
    /// Run when the state is left.
    pub on_exit: Vec<MachineAction>,
}

/// Edge of an input, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineEvent {
    /// From 0 to 1.
    Rising(usize),
    /// From 1 to 0.
    Falling(usize),
}

/// Change of state. All given triggers must hold.
#[derive(Default)]
pub struct MachineTransition {
    /// State it leaves; `None`: every state except `to`.
    pub from: Option<usize>,
    /// State it enters.
    pub to: usize,
    /// Edge at this time point.
    pub on: Option<MachineEvent>,
    /// Shortest time in the state in s.
    pub after: Option<MachineFn>,
    /// Conditions, not 0 means true.
    pub when: Vec<MachineFn>,
    /// Run between `on_exit` of the old and `on_enter` of the new state.
    pub actions: Vec<MachineAction>,
    /// The highest wins, then the first in the list.
    pub priority: i64,
}

/// Behaviour of a state machine ([`Circuit::state_machine`]).
#[derive(Default)]
pub struct Machine {
    /// Name in messages.
    pub name: String,
    /// Inputs, as many as in [`Circuit::machine_slots`].
    pub inputs: Vec<MachineInput>,
    /// States.
    pub states: Vec<MachineState>,
    /// Transitions.
    pub transitions: Vec<MachineTransition>,
}

/// Control names of what a machine keeps ([`Circuit::machine_slots`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineSlots {
    /// Number of the state.
    pub state: String,
    /// Time in s at which the state was entered.
    pub since: String,
    /// Level of each input, 0 or 1.
    pub inputs: Vec<String>,
    /// Variables.
    pub variables: Vec<String>,
    /// Number of the first slot. Order: state, since, inputs, variables.
    first: usize,
}

struct Function {
    terms: Vec<Term>,
    value: Behaviour,
}

struct Action {
    slot: usize,
    value: Function,
}

struct Input {
    value: Function,
    high: Function,
    low: Function,
}

struct Transition {
    to: usize,
    on: Option<MachineEvent>,
    after: Option<Function>,
    when: Vec<Function>,
    actions: Vec<Action>,
}

/// A [`Machine`] with the controls and slots of its circuit.
pub(crate) struct MachineAt {
    name: String,
    /// Slot of the state; the next ones hold the time of entry and the inputs.
    first: usize,
    inputs: Vec<Input>,
    /// `on_enter` and `on_exit` per state.
    states: Vec<[Vec<Action>; 2]>,
    transitions: Vec<Transition>,
    /// Per state the transitions that leave it, in the order in which they are checked.
    leaving: Vec<Vec<usize>>,
}

/// Slot number of the control name `control`; `None`: the name of something else.
pub(super) fn slot_index(control: &str) -> Option<Result<usize>> {
    control.strip_prefix(SLOT_CONTROL).map(super::parse_index)
}

/// Control name of slot `k`.
pub(super) fn slot_control(k: usize) -> String {
    format!("{SLOT_CONTROL}{k}")
}

impl Circuit {
    /// Slots of a new state machine that starts in state number `initial` with these
    /// `variables`. The names in the result are controls of behavioural sources and of the
    /// functions of the machine; [`state_machine`](Self::state_machine) then says what it does.
    ///
    /// The operating point and every point of a DC sweep belong to the initial state, after its
    /// `on_enter`; an input is 1 there when its value is not below `high`. A run without
    /// operating point takes the inputs from its first solution, right after t = 0.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{
    ///     Circuit, Machine, MachineFn, MachineState, MachineTransition, Settings, Waveform,
    /// };
    /// // 1 mA in state 0, 2 mA in state 1; state 1 after 3 us.
    /// let mut c = Circuit::new();
    /// c.resistor("a", "0", 1e3).unwrap();
    /// let slots = c.machine_slots(0, &[], 0);
    /// let amps = Box::new(|v: &[f64]| (v[0] + 1.0) * 1e-3);
    /// c.behavioural_current("0", "a", &[&slots.state], amps, "").unwrap();
    /// let leave = MachineTransition {
    ///     from: Some(0),
    ///     to: 1,
    ///     after: Some(MachineFn::constant(3e-6)),
    ///     ..MachineTransition::default()
    /// };
    /// let machine = Machine {
    ///     name: "m".into(),
    ///     states: vec![MachineState::default(), MachineState::default()],
    ///     transitions: vec![leave],
    ///     ..Machine::default()
    /// };
    /// c.state_machine(&slots, machine).unwrap();
    /// let r = c.run(&Settings { stop: 1e-5, max_step: 1e-5, ..Settings::default() }).unwrap();
    /// let high = r.samples.iter().find(|s| s.volts[1] > 1.5).unwrap();
    /// assert!((high.time - 3e-6).abs() < 1e-11);
    /// ```
    pub fn machine_slots(
        &mut self,
        initial: usize,
        variables: &[f64],
        inputs: usize,
    ) -> MachineSlots {
        let first = self.slots.len();
        self.slots.extend([initial as f64, 0.0]);
        self.slots.resize(first + 2 + inputs, 0.0);
        self.slots.extend(variables);
        let names = |from: usize, n: usize| (from..from + n).map(slot_control).collect();
        MachineSlots {
            state: slot_control(first),
            since: slot_control(first + 1),
            inputs: names(first + 2, inputs),
            variables: names(first + 2 + inputs, variables.len()),
            first,
        }
    }

    /// Let `machine` change the slots `slots` ([`machine_slots`](Self::machine_slots)) during a
    /// transient.
    ///
    /// Timeouts and input thresholds are found to 10 ps or better, whatever the largest step
    /// (at t above 1000 s to 1e-14 of the time). `when` is checked at accepted time points. After
    /// a transition the circuit is solved again at the same time before the next one is checked.
    /// An edge counts only at its time point.
    ///
    /// The run stops with `E0234: state machine '<name>': transition loop without time advance
    /// (>1000 transitions at t=<t>)` when a machine finds no stable state.
    ///
    /// # Errors
    /// A state, input or variable number that does not exist, or an invalid control name.
    pub fn state_machine(&mut self, slots: &MachineSlots, machine: Machine) -> Result<()> {
        let Machine {
            name,
            inputs,
            states,
            transitions,
        } = machine;
        let (count, first) = (states.len(), slots.first);
        let bad = |what: &str| invalid(format!("state machine '{name}': {what}"));
        let initial = self.slots.get(first).copied().unwrap_or(f64::NAN);
        let states_ok = |t: &MachineTransition| t.to < count && t.from.map_or(true, |s| s < count);
        if !(initial < count as f64 && transitions.iter().all(states_ok)) {
            return bad("no such state");
        }
        let input_ok = |t: &MachineTransition| match t.on {
            Some(MachineEvent::Rising(i) | MachineEvent::Falling(i)) => i < inputs.len(),
            None => true,
        };
        if inputs.len() != slots.inputs.len() || !transitions.iter().all(input_ok) {
            return bad("no such input");
        }
        let variables_ok = |list: &[MachineAction]| {
            let known = slots.variables.len();
            list.iter().all(|a| a.variable < known)
        };
        let blocks_ok = |s: &MachineState| variables_ok(&s.on_enter) && variables_ok(&s.on_exit);
        if !(states.iter().all(blocks_ok) && transitions.iter().all(|t| variables_ok(&t.actions))) {
            return bad("no such variable");
        }

        let mut order: Vec<usize> = (0..transitions.len()).collect();
        order.sort_by_key(|&k| std::cmp::Reverse(transitions[k].priority));
        let leaves = |k: usize, state: usize| {
            let t = &transitions[k];
            t.from.map_or(t.to != state, |from| from == state)
        };
        let leaving = (0..count)
            .map(|s| order.iter().copied().filter(|&k| leaves(k, s)).collect())
            .collect();

        let variables = first + 2 + inputs.len();
        let mut at = MachineAt {
            name,
            first,
            inputs: Vec::new(),
            states: Vec::new(),
            transitions: Vec::new(),
            leaving,
        };
        for i in inputs {
            at.inputs.push(Input {
                value: self.function(i.value)?,
                high: self.function(i.high)?,
                low: self.function(i.low)?,
            });
        }
        for s in states {
            let enter = self.actions(s.on_enter, variables)?;
            let exit = self.actions(s.on_exit, variables)?;
            at.states.push([enter, exit]);
        }
        for t in transitions {
            let when = t.when.into_iter().map(|f| self.function(f));
            at.transitions.push(Transition {
                to: t.to,
                on: t.on,
                when: when.collect::<Result<_>>()?,
                after: t.after.map(|f| self.function(f)).transpose()?,
                actions: self.actions(t.actions, variables)?,
            });
        }
        self.machines.push(at);
        Ok(())
    }

    fn function(&mut self, f: MachineFn) -> Result<Function> {
        let terms = f.controls.iter().map(|c| self.control_term(c));
        Ok(Function {
            terms: terms.collect::<Result<_>>()?,
            value: f.value,
        })
    }

    /// `variables`: slot of the first variable.
    fn actions(&mut self, list: Vec<MachineAction>, variables: usize) -> Result<Vec<Action>> {
        list.into_iter()
            .map(|a| {
                Ok(Action {
                    slot: variables + a.variable,
                    value: self.function(a.value)?,
                })
            })
            .collect()
    }
}

/// Solution at one time point.
#[derive(Clone, Copy)]
pub(super) struct Point<'a> {
    pub(super) branch: &'a [usize],
    pub(super) x: &'a [f64],
    pub(super) t: f64,
}

impl Point<'_> {
    fn value(&self, f: &Function, slots: &[f64]) -> f64 {
        let ctl = Controls {
            branch: self.branch,
            drivers: &[],
            drives: &[],
            past: None,
            slots,
        };
        let terms = f.terms.iter().map(|&k| ctl.value(self.x, k, self.t));
        (f.value)(&terms.collect::<Vec<f64>>())
    }

    fn run(&self, actions: &[Action], slots: &mut [f64]) {
        for a in actions {
            slots[a.slot] = self.value(&a.value, slots);
        }
    }
}

/// A timeout this little ahead counts as reached: rounding of the time.
fn rounding(t: f64) -> f64 {
    1e-15 + t.abs() * 1e-14
}

/// First time at which `time - since >= after` holds in spite of rounding.
fn due(since: f64, after: f64) -> f64 {
    let t = since + after;
    t + 4.0 * f64::EPSILON * t.abs()
}

/// How exactly thresholds are found at time `t`: at most this much time passes between the
/// true crossing and the change of state.
fn resolution(t: f64, max_step: f64) -> f64 {
    smax(smin(5e-12, 1e-6 * max_step), rounding(t))
}

/// Share of a step at which a line from `g0 < 0` to `g1 >= 0` is 0.
fn share(g0: f64, g1: f64) -> f64 {
    if g0 < 0.0 && g1 > g0 {
        -g0 / (g1 - g0)
    } else {
        0.0
    }
}

impl Input {
    /// How far the value is beyond the threshold that changes the level `on`; a change from
    /// 0 on. At equal thresholds the level stays 1.
    fn beyond(&self, on: bool, p: &Point<'_>, slots: &[f64]) -> (f64, bool) {
        let v = p.value(&self.value, slots);
        let high = p.value(&self.high, slots);
        if !on {
            return (v - high, v >= high);
        }
        let low = p.value(&self.low, slots);
        (low - v, v <= low && v < high)
    }
}

impl MachineAt {
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// Controls that decide when the state changes.
    pub(super) fn controls(&self) -> impl Iterator<Item = &Term> {
        let inputs = self.inputs.iter();
        let inputs = inputs.flat_map(|i| [&i.value, &i.high, &i.low]);
        let when = self.transitions.iter().flat_map(|t| &t.when);
        inputs.chain(when).flat_map(|f| &f.terms)
    }

    fn state(&self, slots: &[f64]) -> usize {
        // Only numbers of states are ever stored there.
        slots[self.first] as usize
    }

    fn input(&self, i: usize) -> usize {
        self.first + 2 + i
    }

    fn since(&self, slots: &[f64]) -> f64 {
        slots[self.first + 1]
    }

    /// Transitions that can leave the state.
    fn leaving(&self, slots: &[f64]) -> impl Iterator<Item = &Transition> {
        let list = &self.leaving[self.state(slots)];
        list.iter().map(|&k| &self.transitions[k])
    }

    /// First inputs, and `on_enter` of the initial state.
    fn start(&self, p: &Point<'_>, slots: &mut [f64]) {
        slots[self.first + 1] = p.t;
        for (i, input) in self.inputs.iter().enumerate() {
            let (_, high) = input.beyond(false, p, slots);
            slots[self.input(i)] = f64::from(u8::from(high));
        }
        p.run(&self.states[self.state(slots)][0], slots);
    }

    /// Take the inputs of `p`, then at most one transition. Returns whether a slot may have
    /// changed and whether there was a transition.
    fn update(&self, p: &Point<'_>, slots: &mut [f64]) -> (bool, bool) {
        let toggles: Vec<bool> = self
            .inputs
            .iter()
            .enumerate()
            .map(|(k, input)| input.beyond(slots[self.input(k)] != 0.0, p, slots).1)
            .collect();
        for (k, _) in toggles.iter().enumerate().filter(|(_, t)| **t) {
            let slot = &mut slots[self.input(k)];
            *slot = 1.0 - *slot;
        }
        let edge = |event: MachineEvent, slots: &[f64]| match event {
            MachineEvent::Rising(i) => toggles[i] && slots[self.input(i)] != 0.0,
            MachineEvent::Falling(i) => toggles[i] && slots[self.input(i)] == 0.0,
        };
        let since = self.since(slots);
        // Time for the functions of the transition: never before its timeout.
        let fires = |k: usize| {
            let t = &self.transitions[k];
            if !t.on.map_or(true, |event| edge(event, slots)) {
                return None;
            }
            let mut p = *p;
            if let Some(after) = &t.after {
                let due = due(since, p.value(after, slots));
                // Not a number: never.
                if due.is_nan() || due > p.t + rounding(p.t) {
                    return None;
                }
                p.t = smax(p.t, due);
            }
            let holds = |f: &Function| {
                let v = p.value(f, slots);
                v != 0.0 && !v.is_nan()
            };
            t.when.iter().all(holds).then_some((p, k))
        };
        let leaving = &self.leaving[self.state(slots)];
        let Some((late, k)) = leaving.iter().find_map(|&k| fires(k)) else {
            return (toggles.contains(&true), false);
        };
        let t = &self.transitions[k];
        late.run(&self.states[self.state(slots)][1], slots);
        late.run(&t.actions, slots);
        slots[self.first] = t.to as f64;
        slots[self.first + 1] = p.t;
        p.run(&self.states[t.to][0], slots);
        (true, true)
    }

    /// Next timeout after `p`.
    fn next_timeout(&self, p: &Point<'_>, slots: &[f64]) -> f64 {
        let after = self.leaving(slots).filter_map(|t| t.after.as_ref());
        after
            .map(|f| due(self.since(slots), p.value(f, slots)))
            .filter(|&due| due > p.t + rounding(p.t))
            .fold(f64::INFINITY, smin)
    }

    /// Share of the step from `a` to `b` at which an input changes, and at which a timeout that
    /// moved during the step passes by more than `resolution`. Infinity: not in this step.
    fn crossings(&self, a: &Point<'_>, b: &Point<'_>, slots: &[f64], resolution: f64) -> [f64; 2] {
        let [mut input, mut timeout] = [f64::INFINITY; 2];
        for (k, i) in self.inputs.iter().enumerate() {
            let on = slots[self.input(k)] != 0.0;
            if let (g1, true) = i.beyond(on, b, slots) {
                input = smin(input, share(i.beyond(on, a, slots).0, g1));
            }
        }
        for f in self.leaving(slots).filter_map(|t| t.after.as_ref()) {
            let late = |p: &Point<'_>| p.t - due(self.since(slots), p.value(f, slots));
            let (g0, g1) = (late(a), late(b));
            if g0 < -rounding(a.t) && g1 > resolution {
                timeout = smin(timeout, share(g0, g1));
            }
        }
        [input, timeout]
    }
}

/// Start all machines of `c` at the first solution `p`. Returns whether a slot changed.
pub(super) fn start(c: &Circuit, p: &Point<'_>, slots: &mut [f64]) -> bool {
    let before = slots.to_vec();
    for m in &c.machines {
        m.start(p, slots);
    }
    before != slots
}

/// Next timeout of a machine after `p`, infinity if none.
pub(super) fn next_timeout(c: &Circuit, p: &Point<'_>, slots: &[f64]) -> f64 {
    let all = c.machines.iter().map(|m| m.next_timeout(p, slots));
    all.fold(f64::INFINITY, smin)
}

/// Transitions at one time point, with the solutions right after them.
pub(super) struct Chain {
    t: f64,
    /// Transitions per machine.
    count: Vec<u32>,
}

impl Chain {
    pub(super) fn new(c: &Circuit, t: f64) -> Self {
        Self {
            t,
            count: vec![0; c.machines.len()],
        }
    }

    /// [`MachineAt::update`] of every machine.
    pub(super) fn update(
        &mut self,
        c: &Circuit,
        p: &Point<'_>,
        slots: &mut [f64],
    ) -> Result<(bool, bool)> {
        let mut all = (false, false);
        for (m, count) in c.machines.iter().zip(&mut self.count) {
            let (changed, fired) = m.update(p, slots);
            all = (all.0 | changed, all.1 | fired);
            *count += u32::from(fired);
            if *count > MAX_TRANSITIONS {
                return Err(Error::Solver(format!(
                    "E0234: state machine '{}': transition loop without time advance \
                     (>{MAX_TRANSITIONS} transitions at t={})",
                    m.name,
                    super::describe::format_g(self.t, 9)
                )));
            }
        }
        Ok(all)
    }
}

/// Search for the time at which an input crosses its threshold.
///
/// A step that crosses it is repeated so that it ends just before the crossing; the step that
/// crosses it at last is as short as [`resolution`]. So the crossing is inside of that step,
/// whatever the shape of the curve.
#[derive(Debug, Clone, Copy)]
pub(super) struct Search {
    /// Largest next step.
    pub(super) step: f64,
    /// Largest step after that one.
    then: f64,
    /// Repetitions of the step at hand.
    cuts: u32,
}

impl Search {
    pub(super) const OFF: Self = Self {
        step: f64::INFINITY,
        then: f64::INFINITY,
        cuts: 0,
    };

    /// The step from `a` to `b` goes too far beyond an event: it must be repeated with
    /// [`Self::step`].
    pub(super) fn cut(
        &mut self,
        c: &Circuit,
        a: &Point<'_>,
        b: &Point<'_>,
        dt: f64,
        slots: &[f64],
        max_step: f64,
    ) -> bool {
        let resolution = resolution(b.t, max_step);
        if dt <= 1.5 * resolution {
            return false;
        }
        let first = |x: [f64; 2], y: [f64; 2]| [smin(x[0], y[0]), smin(x[1], y[1])];
        let all = c.machines.iter();
        let [input, timeout] = all
            .map(|m| m.crossings(a, b, slots, resolution))
            .fold([f64::INFINITY; 2], first);
        let share = smin(input, timeout);
        if share == f64::INFINITY {
            return false;
        }
        // Every second time half of the step: a curve can hold up the interpolation.
        let before = if self.cuts % 2 == 1 {
            0.5 * dt
        } else {
            share * dt - 0.5 * resolution
        };
        self.step = before.clamp(resolution, dt - 0.5 * resolution);
        // A timeout is a limit of the next step anyway.
        self.then = if input <= timeout {
            resolution
        } else {
            f64::INFINITY
        };
        self.cuts += 1;
        true
    }

    /// The step `dt` was accepted.
    pub(super) fn accepted(&mut self, dt: f64) {
        if self.step == f64::INFINITY {
            return;
        }
        // Not there yet: the curve is flatter than assumed.
        let next = if dt >= self.step * (1.0 - 1e-9) {
            self.then
        } else {
            f64::INFINITY
        };
        *self = Self {
            step: next,
            then: 4.0 * next,
            cuts: 0,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(transitions: Vec<MachineTransition>) -> Machine {
        Machine {
            name: "m".into(),
            states: vec![MachineState::default(), MachineState::default()],
            transitions,
            ..Machine::default()
        }
    }

    #[test]
    fn numbers_that_do_not_exist_are_refused() {
        let text = |t: MachineTransition| {
            let mut c = Circuit::new();
            let slots = c.machine_slots(0, &[], 0);
            let r = c.state_machine(&slots, machine(vec![t]));
            assert!(c.machines.is_empty());
            r.expect_err("refused").message().to_owned()
        };
        let state = MachineTransition {
            to: 2,
            ..MachineTransition::default()
        };
        assert_eq!(text(state), "state machine 'm': no such state");
        let input = MachineTransition {
            on: Some(MachineEvent::Rising(0)),
            ..MachineTransition::default()
        };
        assert_eq!(text(input), "state machine 'm': no such input");
        let variable = MachineTransition {
            actions: vec![MachineAction {
                variable: 0,
                value: MachineFn::constant(1.0),
            }],
            ..MachineTransition::default()
        };
        assert_eq!(text(variable), "state machine 'm': no such variable");
        let mut c = Circuit::new();
        let slots = c.machine_slots(2, &[], 0);
        let e = c.state_machine(&slots, machine(vec![]));
        assert_eq!(
            e.expect_err("initial state").message(),
            "state machine 'm': no such state"
        );
    }

    #[test]
    fn a_source_reads_only_slots_that_exist() {
        let mut c = Circuit::new();
        let slots = c.machine_slots(0, &[7.0], 0);
        let value = || Box::new(|v: &[f64]| v[0]);
        c.behavioural_voltage("a", "0", &[&slots.variables[0]], value(), None)
            .expect("slot 2");
        let e = c.behavioural_voltage("b", "0", &["#S3"], value(), None);
        assert_eq!(e.expect_err("no slot 3").message(), "no slot #S3");
    }

    /// Order of the check: priority, then place in the list; `None` is every state except the
    /// target.
    #[test]
    fn priority_and_any_state() {
        let t = |from, to, priority| MachineTransition {
            from,
            to,
            priority,
            ..MachineTransition::default()
        };
        let mut c = Circuit::new();
        let slots = c.machine_slots(0, &[], 0);
        let list = vec![
            t(Some(0), 1, 0),
            t(None, 1, 5),
            t(Some(0), 0, 5),
            t(Some(1), 0, -1),
        ];
        c.state_machine(&slots, machine(list)).expect("machine");
        assert_eq!(c.machines[0].leaving, [vec![1, 2, 0], vec![3]]);
    }

    /// At equal thresholds a constant value gives one edge, not one per check.
    #[test]
    fn equal_thresholds_do_not_toggle() {
        let mut c = Circuit::new();
        let slots = c.machine_slots(0, &[], 1);
        let one = || MachineFn::constant(1.0);
        let input = MachineInput {
            value: one(),
            high: one(),
            low: one(),
        };
        let m = Machine {
            inputs: vec![input],
            ..machine(vec![])
        };
        c.state_machine(&slots, m).expect("machine");
        let p = Point {
            branch: &[],
            x: &[],
            t: 0.0,
        };
        let mut s = c.slots.clone();
        assert_eq!(c.machines[0].update(&p, &mut s), (true, false));
        assert_eq!(c.machines[0].update(&p, &mut s), (false, false));
        assert_eq!(s[2], 1.0);
    }
}
