// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! State machines of part instances (library/SPEC.md section 11, LoHuWiKa#229).
//!
//! Expressions read the state, the time of entry, inputs and variables as voltages of names
//! that are no nets, for example `#(x1.count:memory)`. [`Builder`] maps them to the slots of
//! the circuit.

use std::collections::BTreeMap;

use lohuwika_core::sim::circuit::{
    Machine, MachineAction, MachineEvent, MachineFn, MachineInput, MachineState, MachineTransition,
};
use lohuwika_libformat::part::def::{
    ActionDef, BranchDef, BranchQuantity, RawValue, StateMachineDef,
};

use super::build::Builder;
use super::expand::{at, Call, Expander, Item, ItemKind, SignalColumn};
use super::expr::Scope;
use super::library::{PartError, Place};
use crate::expr::{compile, node, number, CompileOptions, ExprKind, ExprPtr};
use crate::import::behaviour;

/// Names of a state machine for the expressions of its part.
#[derive(Debug, Default, Clone)]
pub(crate) struct Names {
    /// Instance.
    path: String,
    /// States by number.
    states: Vec<String>,
    /// Inputs and variables: name -> memory name.
    values: BTreeMap<String, String>,
}

fn memory(name: String) -> ExprPtr {
    node(ExprKind::Voltage { name, name2: None }, Vec::new())
}

impl Names {
    pub(super) fn new(path: &str, sm: &StateMachineDef) -> Self {
        let inputs = sm.inputs.iter().map(|i| &i.name);
        let variables = sm.variables.iter().map(|(n, _)| n);
        Self {
            path: path.to_owned(),
            states: sm.states.iter().map(|s| s.name.clone()).collect(),
            values: inputs
                .chain(variables)
                .map(|n| (n.clone(), format!("#({path}.{n}:memory)")))
                .collect(),
        }
    }

    fn state_memory(&self) -> String {
        format!("#({} state)", self.path)
    }

    fn since_memory(&self) -> String {
        format!("#({} since)", self.path)
    }

    /// Value of the name `n`, `None` if it is none of the state machine.
    pub(super) fn name(&self, n: &str) -> Option<ExprPtr> {
        if n == "time_in_state" {
            let time = node(ExprKind::Time, Vec::new());
            let since = memory(self.since_memory());
            return Some(node(ExprKind::Binary("-"), vec![time, since]));
        }
        self.values.get(n).map(|m| memory(m.clone()))
    }

    /// `in_state(state)`.
    pub(super) fn in_state(&self, state: &str) -> Result<ExprPtr, String> {
        let k = self.states.iter().position(|s| s == state);
        k.map(|k| self.is(k))
            .ok_or_else(|| format!("unknown state '{state}'"))
    }

    fn is(&self, k: usize) -> ExprPtr {
        let state = memory(self.state_memory());
        node(ExprKind::Binary("=="), vec![state, number(k as f64)])
    }
}

/// State machine of one instance.
#[derive(Debug)]
pub(crate) struct MachinePlan {
    names: Names,
    initial: usize,
    variables: Vec<(String, f64)>,
    /// Name, then value, `high` and `low`.
    inputs: Vec<(String, [ExprPtr; 3])>,
    /// `on_enter` and `on_exit` per state.
    states: Vec<[Actions; 2]>,
    transitions: Vec<Transition>,
    place: Place,
}

/// Variables by number with their new values.
type Actions = Vec<(usize, ExprPtr)>;

#[derive(Debug)]
struct Transition {
    from: Option<usize>,
    to: usize,
    on: Option<MachineEvent>,
    after: Option<ExprPtr>,
    when: Vec<ExprPtr>,
    actions: Actions,
    priority: i64,
}

/// Expressions of `sm` as written, for the search for `I()`.
pub(super) fn texts(sm: &StateMachineDef) -> impl Iterator<Item = &str> {
    let raws = sm
        .inputs
        .iter()
        .flat_map(|i| [&i.high, &i.low])
        .chain(
            sm.states
                .iter()
                .flat_map(|s| s.values.iter().map(|(_, v)| v)),
        )
        .chain(sm.transitions.iter().filter_map(|t| t.after.as_ref()));
    let raws = raws.filter_map(raw_text);
    let actions = sm
        .states
        .iter()
        .flat_map(|s| s.on_enter.iter().chain(&s.on_exit));
    let actions = actions.chain(sm.transitions.iter().flat_map(|t| &t.actions));
    let when = sm.transitions.iter().flat_map(|t| &t.when);
    let inputs = sm.inputs.iter().map(|i| i.expr.as_str());
    raws.chain(actions.map(|a| a.expr.as_str()))
        .chain(when.map(String::as_str))
        .chain(inputs)
}

/// Text of a value that is an expression.
pub(super) fn raw_text(raw: &RawValue) -> Option<&str> {
    match raw {
        RawValue::Expr(e) => Some(e),
        _ => None,
    }
}

impl Expander<'_> {
    /// Value that may change during the run.
    fn value(
        &mut self,
        raw: &RawValue,
        scope: &Scope,
        what: &str,
        place: &Place,
    ) -> Option<ExprPtr> {
        match raw {
            RawValue::Expr(text) => self.expression(text, scope, what, place),
            raw => self.number(raw, scope, what, place).map(number),
        }
    }

    /// State machine of the instance, with the result columns of its state and variables.
    pub(super) fn machine(&mut self, call: &Call<'_>, sm: &StateMachineDef, scope: &Scope) {
        let Some(names) = &scope.machine else { return };
        let place = at(call.def, sm.pos);
        let path = &call.path;
        let state = ("state".to_owned(), names.state_memory());
        // A variable named `state` is reported at the column of the state.
        let variables = sm.variables.iter().filter(|(n, _)| n != "state");
        let variables = variables.map(|(n, _)| (n.clone(), names.values[n].clone()));
        for (name, slot) in std::iter::once(state).chain(variables) {
            let net = format!("s({path}.{name})");
            let branches = call.def.model.branches.iter().map(|b| &b.name);
            let mut others = branches.chain(scope.signals.keys());
            let twice = name == "state" && names.values.contains_key(&name);
            if twice || others.any(|n| *n == name) {
                let text = format!(
                    "'{name}' of the state machine: another value has the same name, both are \
                     one result column"
                );
                self.error("E0209", &place, text);
                continue;
            }
            self.plan.signals.push(SignalColumn {
                net: net.clone(),
                unit: "1".to_owned(),
            });
            self.plan.items.push(Item {
                name: format!("{path}.{name}"),
                nets: vec![net],
                pins: vec![None],
                kind: ItemKind::Signal {
                    expr: memory(slot),
                    tau: None,
                    state: [None, None],
                },
                meter: None,
                place: place.clone(),
            });
        }

        let mut inputs = Vec::new();
        for i in &sm.inputs {
            let what = format!("input '{}'", i.name);
            let value = self.expression(&i.expr, scope, &what, &place);
            let high = self.value(&i.high, scope, &format!("high of {what}"), &place);
            let low = self.value(&i.low, scope, &format!("low of {what}"), &place);
            if let (Some(value), Some(high), Some(low)) = (value, high, low) {
                inputs.push((i.name.clone(), [value, high, low]));
            }
        }
        let mut states = Vec::new();
        for s in &sm.states {
            let mut block = |key: &str, list: &[ActionDef]| {
                let what = format!("{key} of state '{}'", s.name);
                self.actions(list, sm, scope, &what, &place)
            };
            states.push([block("on_enter", &s.on_enter), block("on_exit", &s.on_exit)]);
        }
        let mut transitions = Vec::new();
        for (k, t) in sm.transitions.iter().enumerate() {
            let what = format!("transition {}", k + 1);
            let after = match &t.after {
                None => None,
                Some(raw) => {
                    let what = format!("after of {what}");
                    let after = self.value(raw, scope, &what, &place);
                    if after
                        .as_ref()
                        .is_some_and(|e| matches!(e.kind, ExprKind::Number(v) if v < 0.0))
                    {
                        self.error("E0211", &place, format!("{what} must not be negative"));
                    }
                    after
                }
            };
            let on = t.on.as_ref().and_then(|(input, rising)| {
                let i = sm.inputs.iter().position(|i| i.name == *input)?;
                Some(if *rising {
                    MachineEvent::Rising(i)
                } else {
                    MachineEvent::Falling(i)
                })
            });
            let mut when = Vec::new();
            for text in &t.when {
                when.extend(self.expression(text, scope, &format!("when of {what}"), &place));
            }
            transitions.push(Transition {
                from: t.from,
                to: t.to,
                on,
                after,
                when,
                actions: self.actions(&t.actions, sm, scope, &format!("actions of {what}"), &place),
                priority: t.priority,
            });
        }
        self.plan.machines.push(MachinePlan {
            names: names.clone(),
            initial: sm.initial,
            variables: sm.variables.clone(),
            inputs,
            states,
            transitions,
            place,
        });
    }

    fn actions(
        &mut self,
        list: &[ActionDef],
        sm: &StateMachineDef,
        scope: &Scope,
        what: &str,
        place: &Place,
    ) -> Actions {
        let mut actions = Vec::new();
        for a in list {
            let Some(k) = sm.variables.iter().position(|(n, _)| *n == a.variable) else {
                self.error(
                    "E0209",
                    place,
                    format!("{what}: unknown variable '{}'", a.variable),
                );
                continue;
            };
            actions.extend(self.expression(&a.expr, scope, what, place).map(|e| (k, e)));
        }
        actions
    }

    /// Value of a branch with mode `state_machine`: that of the state, else `value` of the
    /// branch, else 0 A or 0 W.
    pub(super) fn state_values(
        &mut self,
        call: &Call<'_>,
        b: &BranchDef,
        fallback: Option<&RawValue>,
        scope: &Scope,
        place: &Place,
    ) -> Option<ExprPtr> {
        let (sm, names) = (
            call.def.model.state_machine.as_ref()?,
            scope.machine.as_ref()?,
        );
        let ohms = b.quantity == BranchQuantity::Resistance;
        let mut all = true;
        let mut value = |this: &mut Self, raw: &RawValue, what: &str| {
            let v = this.value(raw, scope, what, place);
            if matches!(&v, Some(e) if ohms && matches!(e.kind, ExprKind::Number(r) if !(r > 0.0 && r.is_finite())))
            {
                this.error(
                    "E0211",
                    place,
                    format!("resistance of {what} must be positive"),
                );
            }
            all &= v.is_some();
            v
        };
        let what = format!("branch '{}'", b.name);
        let rest = fallback.map(|raw| value(self, raw, &what));
        let mut chosen = Vec::new();
        let mut missing = None;
        for (k, s) in sm.states.iter().enumerate() {
            match s.values.iter().find(|(n, _)| *n == b.name) {
                Some((_, raw)) => {
                    let v = value(self, raw, &format!("{what} in state '{}'", s.name));
                    chosen.extend(v.map(|v| (k, v)));
                }
                None if rest.is_none() => missing = Some(&s.name),
                None => {}
            }
        }
        if let (true, Some(state)) = (ohms, missing) {
            let text = format!("{what} has no resistance in state '{state}'");
            self.error("E0209", place, text);
            return None;
        }
        if !all {
            return None;
        }
        // Without a gap the last state needs no question.
        let rest = match (rest.flatten(), missing) {
            (Some(v), _) => v,
            (None, None) => chosen.pop()?.1,
            (None, Some(_)) => number(0.0),
        };
        let choose =
            |rest, (k, v): (usize, ExprPtr)| node(ExprKind::Ternary, vec![names.is(k), v, rest]);
        Some(chosen.into_iter().rev().fold(rest, choose))
    }
}

impl Builder<'_> {
    /// Slots of the machine; every expression can name them.
    pub(super) fn machine_slots(&mut self, m: &MachinePlan) {
        let init: Vec<f64> = m.variables.iter().map(|(_, v)| *v).collect();
        let slots = self.circuit.machine_slots(m.initial, &init, m.inputs.len());
        self.memory
            .insert(m.names.state_memory(), slots.state.clone());
        self.memory
            .insert(m.names.since_memory(), slots.since.clone());
        let names = m.inputs.iter().map(|(n, _)| n);
        let names = names.chain(m.variables.iter().map(|(n, _)| n));
        for (name, slot) in names.zip(slots.inputs.iter().chain(&slots.variables)) {
            self.memory
                .insert(m.names.values[name].clone(), slot.clone());
        }
        self.machines.push(slots);
    }

    /// Behaviour of machine number `k` of the plan.
    pub(super) fn machine(&mut self, k: usize, m: &MachinePlan) -> Result<(), PartError> {
        let error =
            |text: &str| PartError::new("E0211", &m.place, format!("{}: {text}", m.names.path));
        let mut f = |e: &ExprPtr| {
            let tape = compile(e, &CompileOptions::default()).map_err(|e| error(e.message()))?;
            let controls = self.controls(&tape).map_err(|e| error(&e))?;
            for &t in &tape.breakpoints {
                self.circuit.breakpoint(t).map_err(|e| error(e.message()))?;
            }
            let controls: Vec<&str> = controls.iter().map(String::as_str).collect();
            Ok(MachineFn::new(&controls, behaviour::value(tape)))
        };
        let mut inputs = Vec::new();
        for (_, [value, high, low]) in &m.inputs {
            inputs.push(MachineInput {
                value: f(value)?,
                high: f(high)?,
                low: f(low)?,
            });
        }
        let mut actions = |list: &Actions| {
            let action = |(variable, e): &(usize, ExprPtr)| {
                Ok(MachineAction {
                    variable: *variable,
                    value: f(e)?,
                })
            };
            list.iter()
                .map(action)
                .collect::<Result<Vec<_>, PartError>>()
        };
        let mut states = Vec::new();
        for [enter, exit] in &m.states {
            states.push(MachineState {
                on_enter: actions(enter)?,
                on_exit: actions(exit)?,
            });
        }
        let run = m.transitions.iter().map(|t| actions(&t.actions));
        let run = run.collect::<Result<Vec<_>, _>>()?;
        let mut transitions = Vec::new();
        for (t, actions) in m.transitions.iter().zip(run) {
            transitions.push(MachineTransition {
                from: t.from,
                to: t.to,
                on: t.on,
                after: t.after.as_ref().map(&mut f).transpose()?,
                when: t.when.iter().map(&mut f).collect::<Result<_, _>>()?,
                actions,
                priority: t.priority,
            });
        }
        let machine = Machine {
            name: m.names.path.clone(),
            inputs,
            states,
            transitions,
        };
        self.circuit
            .state_machine(&self.machines[k], machine)
            .map_err(|e| error(e.message()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::to_string;

    fn names() -> Names {
        Names {
            path: "x1".to_owned(),
            states: vec!["off".to_owned(), "on".to_owned()],
            values: [("count".to_owned(), "#(x1.count:memory)".to_owned())].into(),
        }
    }

    #[test]
    fn a_state_machine_name_reads_its_memory() {
        let show = |n: &str| names().name(n).map(|e| to_string(&e));
        assert_eq!(show("count").as_deref(), Some("v(#(x1.count:memory))"));
        let want = "(time - v(#(x1 since)))";
        assert_eq!(show("time_in_state").as_deref(), Some(want));
        assert_eq!(show("other"), None);
    }

    #[test]
    fn in_state_compares_the_state_number() {
        // "on" is the second state: number 1.
        let got = names().in_state("on").map(|e| to_string(&e));
        assert_eq!(got.as_deref(), Ok("(v(#(x1 state)) == 1)"));
        let got = names().in_state("broken").map(|e| to_string(&e));
        assert_eq!(got, Err("unknown state 'broken'".to_owned()));
    }
}
