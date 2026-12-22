// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#211 R7: manufactured solution on an RC node (`tests/oracle/circuits/mms_rc.ckt`).
//!
//! v(t) is chosen, the current source that makes it exact is computed analytically, and the
//! solver result must stay within the step-size bound of `tests/oracle/limits.txt` (R7).
#![allow(clippy::unwrap_used)]

#[path = "support/invariant.rs"]
mod invariant;

use invariant::{assert_r9, mms, Limits, Net};
use lohuwika_core::sim::circuit::{Method, TIME_CONTROL};
use lohuwika_math::{cos, exp, sin};

/// Chosen solution `v(t) = v0 + va sin(w t) + vd exp(-t / tau)` and its derivative.
#[derive(Debug, Clone, Copy)]
struct Solution {
    v0: f64,
    va: f64,
    w: f64,
    vd: f64,
    tau: f64,
}

impl Solution {
    fn of(net: &Net) -> Self {
        Self {
            v0: net.param("v0"),
            va: net.param("va"),
            w: std::f64::consts::TAU * net.param("f"),
            vd: net.param("vd"),
            tau: net.param("tau"),
        }
    }

    fn v(self, t: f64) -> f64 {
        self.v0 + self.va * sin(self.w * t) + self.vd * exp(-t / self.tau)
    }

    fn dv(self, t: f64) -> f64 {
        self.va * self.w * cos(self.w * t) - self.vd / self.tau * exp(-t / self.tau)
    }

    /// `M2 >= max |v''|`.
    fn m2(self) -> f64 {
        self.va * self.w * self.w + self.vd / (self.tau * self.tau)
    }

    /// `M3 >= max |v'''|`.
    fn m3(self) -> f64 {
        self.va * self.w * self.w * self.w + self.vd / (self.tau * self.tau * self.tau)
    }

    /// Global error bound of limits.txt R7 for step `h`, time constant `rc` of the node.
    fn bound(self, method: Method, h: f64, rc: f64) -> f64 {
        match method {
            Method::Trapezoid => h * h / 2.0 * self.m2() + rc * h * h / 12.0 * self.m3(),
            _ => rc * h / 2.0 * self.m2(),
        }
    }
}

/// Run `mms_rc` with `method`; the source current is `(1 + err) * (C v' + v / R)`.
fn check(method: Method, err: f64) -> Result<(), String> {
    let mut net = Net::load("mms_rc");
    net.settings.method = method;
    let sol = Solution::of(&net);
    let (r, c) = (net.value("r1"), net.value("c1"));
    assert_eq!(net.ics, [("n".to_owned(), sol.v(0.0))], "ic must be v(0)");
    let mut p = net.build();
    let source = move |x: &[f64]| (1.0 + err) * (c * sol.dv(x[0]) + sol.v(x[0]) / r);
    p.circuit
        .behavioural_current("0", "n", &[TIME_CONTROL], Box::new(source), "")
        .unwrap();
    let tr = p.run();
    let s = &net.settings;
    let label = format!("mms_rc {method:?}");
    let bound = sol.bound(method, s.max_step, r * c);
    mms(
        &label,
        "n",
        &tr.times(),
        &tr.volts("n"),
        |t| sol.v(t),
        bound,
    )
}

#[test]
fn mms_trapezoid() {
    check(Method::Trapezoid, 0.0).unwrap();
}

#[test]
fn mms_backward_euler() {
    check(Method::BackwardEuler, 0.0).unwrap();
}

#[test]
fn mms_detects_wrong_source() {
    let l = Limits::load();
    for method in [Method::Trapezoid, Method::BackwardEuler] {
        let err = check(method, l.get("corrupt_source_rel")).unwrap_err();
        assert_r9(&err, "MMS");
        assert!(
            err.starts_with(&format!("MMS: mms_rc {method:?}: t=")),
            "{err}"
        );
        assert!(err.contains(", node=n,"), "{err}");
    }
}
