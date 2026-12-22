// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Pins of subcircuit and part instances for the signal `i(<instance>.<pin>)`
//! (LoHuWiKa#219): which device terminals lie behind which pin.
//!
//! The nets alone do not tell: two pins of an instance may be on one net outside.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use lohuwika_core::sim::circuit::Terminal;

/// One pin of an instance.
#[derive(Clone, Debug, PartialEq)]
struct Pin {
    /// `<instance>.<pin>`, lower case.
    name: String,
    /// Pin of the instance around it that this pin is wired to directly.
    outer: Option<usize>,
    /// Net outside of the pin.
    net: String,
}

/// End of a connection without an element inside a part: its net, and the pin if it is one.
pub(crate) type End = (String, Option<usize>);

/// Pins of all instances of a netlist and the device terminals behind them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pins {
    instances: BTreeSet<String>,
    list: Vec<Pin>,
    taps: Vec<(usize, usize, Terminal)>,
    /// Inner nets of parts that are one node with a pin.
    inner: BTreeMap<String, usize>,
    /// Pins that are one node with another pin or with ground inside the part.
    joined: BTreeSet<usize>,
}

/// Why `i(<instance>.<pin>)` is no signal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinError {
    /// `E0520`, `E0521` or `E0522`.
    pub code: &'static str,
    /// Message without the code.
    pub message: String,
}

impl fmt::Display for PinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for PinError {}

impl Pins {
    pub(crate) fn add_instance(&mut self, name: &str) {
        self.instances.insert(name.to_owned());
    }

    /// Pin `pin` of `instance` on `net`, wired to the pin `outer` of the instance around it.
    pub(crate) fn add(
        &mut self,
        instance: &str,
        pin: &str,
        net: &str,
        outer: Option<usize>,
    ) -> usize {
        self.list.push(Pin {
            name: format!("{instance}.{}", pin.to_ascii_lowercase()),
            outer,
            net: net.to_owned(),
        });
        self.list.len() - 1
    }

    /// `terminal` of `device` is wired to `pin`.
    pub(crate) fn tap(&mut self, pin: Option<usize>, device: usize, terminal: Terminal) {
        if let Some(pin) = pin {
            self.taps.push((pin, device, terminal));
        }
    }

    /// The pin that is one node with the inner net `net` of a part.
    pub(crate) fn of_inner(&self, net: &str) -> Option<usize> {
        self.inner.get(net).copied()
    }

    /// `pin` and the pins around it that carry its current.
    fn chain(&self, pin: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(pin), |&k| {
            let p = &self.list[k];
            p.outer.or_else(|| self.of_inner(&p.net))
        })
    }

    /// Take over the connections without an element of all parts.
    pub(crate) fn join(&mut self, shorts: &[(End, End)]) {
        let mut groups: Vec<BTreeSet<End>> = Vec::new();
        for (a, b) in shorts {
            // A pin is itself, whatever its net: two pins may share one.
            let key = |(net, pin): &End| match pin {
                Some(_) => (String::new(), *pin),
                None => (net.clone(), None),
            };
            let mut group = BTreeSet::from([key(a), key(b)]);
            groups.retain_mut(|g| {
                let apart = g.is_disjoint(&group);
                if !apart {
                    group.append(g);
                }
                apart
            });
            groups.push(group);
        }
        let mut joined = Vec::new();
        for g in &groups {
            let pins: Vec<usize> = g.iter().filter_map(|(_, pin)| *pin).collect();
            let ground = g.iter().any(|(net, pin)| pin.is_none() && net == "0");
            if let ([pin], false) = (pins.as_slice(), ground) {
                let nets = g.iter().filter(|(_, pin)| pin.is_none());
                self.inner.extend(nets.map(|(net, _)| (net.clone(), *pin)));
            } else {
                joined.extend(pins);
            }
        }
        for pin in joined {
            let all: Vec<usize> = self.chain(pin).collect();
            self.joined.extend(all);
        }
    }

    /// Terminals behind the pin `name` (`<instance>.<pin>`, lower case).
    ///
    /// # Errors
    /// Unknown instance (E0520) or pin (E0521), or a pin whose current is not defined
    /// (E0522).
    pub(crate) fn terminals(&self, name: &str) -> Result<Vec<(usize, Terminal)>, PinError> {
        let (instance, pin) = name.rsplit_once('.').unwrap_or((name, ""));
        let error = |code, message| Err(PinError { code, message });
        let Some(asked) = self.list.iter().position(|p| p.name == name) else {
            if self.instances.contains(instance) {
                return error("E0521", format!("instance {instance} has no pin {pin}"));
            }
            return error("E0520", format!("unknown instance in i(): {instance}"));
        };
        if self.joined.contains(&asked) {
            let text = format!(
                "pin {pin} of instance {instance} is one node with another pin or ground \
                 inside the part: its current is not defined"
            );
            return error("E0522", text);
        }
        let behind = |&&(pin, ..): &&(usize, usize, Terminal)| self.chain(pin).any(|k| k == asked);
        let taps = self.taps.iter().filter(behind);
        Ok(taps.map(|&(_, device, t)| (device, t)).collect())
    }
}

/// `<instance>.<pin>` of the signal `text` when it has that form: the name of an instance
/// starts with `x`.
pub(crate) fn pin_signal(text: &str) -> Option<&str> {
    let name = text.strip_prefix("i(")?.strip_suffix(')')?;
    (name.starts_with('x') && name.contains('.')).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part() -> Pins {
        let mut p = Pins::default();
        p.add_instance("x1");
        for pin in ["A", "B", "C"] {
            p.add("x1", pin, "net", None);
        }
        for k in 0..3 {
            p.tap(Some(k), 10 + k, Terminal::A);
        }
        p
    }

    #[test]
    fn terminals_belong_to_their_pin_also_on_one_net() {
        let p = part();
        assert_eq!(p.terminals("x1.b"), Ok(vec![(11, Terminal::A)]));
        let e = p.terminals("x1.d").expect_err("no signal");
        assert_eq!(e.to_string(), "E0521: instance x1 has no pin d");
        let e = p.terminals("x1.x2.a").expect_err("no signal");
        assert_eq!(e.to_string(), "E0520: unknown instance in i(): x1.x2");
    }

    #[test]
    fn a_pin_of_an_inner_instance_counts_for_the_outer_pin() {
        let mut p = part();
        p.add_instance("x1.x2");
        let inner = p.add("x1.x2", "p", "net", Some(0));
        p.tap(Some(inner), 20, Terminal::B);
        let both = vec![(10, Terminal::A), (20, Terminal::B)];
        assert_eq!(p.terminals("x1.a"), Ok(both));
        assert_eq!(p.terminals("x1.x2.p"), Ok(vec![(20, Terminal::B)]));
    }

    #[test]
    fn inner_nets_follow_their_pin_and_joined_pins_have_no_current() {
        let mut p = part();
        let net = |n: &str| (n.to_owned(), None);
        let pin = |k: usize| ("net".to_owned(), Some(k));
        p.join(&[
            (net("x1.m"), net("x1.n")),
            (pin(0), net("x1.m")),
            (pin(1), pin(2)),
        ]);
        assert_eq!((p.of_inner("x1.n"), p.of_inner("x1.k")), (Some(0), None));
        assert!(p.terminals("x1.a").is_ok());
        for name in ["b", "c"] {
            let e = p.terminals(&format!("x1.{name}")).expect_err("no signal");
            let text = format!(
                "E0522: pin {name} of instance x1 is one node with another pin or ground \
                 inside the part: its current is not defined"
            );
            assert_eq!(e.to_string(), text);
        }
        let mut p = part();
        p.join(&[(pin(0), net("0"))]);
        assert_eq!(p.terminals("x1.a").expect_err("no signal").code, "E0522");
    }

    #[test]
    fn only_names_of_instances_are_pin_signals() {
        assert_eq!(pin_signal("i(x1.x2.p)"), Some("x1.x2.p"));
        for other in ["i(l.x1.l1)", "i(x1)", "v(x1.p)", "i(x1.p"] {
            assert_eq!(pin_signal(other), None, "{other}");
        }
    }
}
