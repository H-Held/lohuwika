// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! One plan for many runs of a circuit whose values differ (LoHuWiKa#198).
//!
//! A plan is used again only when a new one would do the same operations: same symbols, same
//! coefficients 0 and 1 (the planner leaves them out), and the same pivot order. The pivots
//! depend on the values, so each run computes its order and compares it.

use super::code::{Program, Stmt};
use super::lu::{Order, Stamps, Terms};
use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The last plan of the runs that share it ([`Settings::plans`](super::super::Settings::plans)).
///
/// ```
/// use lohuwika_core::sim::circuit::{Circuit, Plans, Settings, Waveform};
/// use lohuwika_core::sim::circuit::{LteMethod, Method};
/// use std::sync::Arc;
///
/// let plans = Arc::new(Plans::default());
/// let settings = Settings {
///     stop: 1e-3,
///     max_step: 1e-5,
///     adaptive: true,
///     method: Method::Trapezoid,
///     lte_method: LteMethod::Predictor,
///     predict_guess: true,
///     compiled: true,
///     plans: Some(Arc::clone(&plans)),
///     ..Settings::default()
/// };
/// for ohms in [1e3, 1.1e3, 1.2e3] {
///     let mut c = Circuit::new();
///     c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "").unwrap();
///     c.resistor("in", "out", ohms).unwrap();
///     c.capacitor("out", "0", 1e-7).unwrap();
///     c.run_table(&settings).unwrap();
/// }
/// assert_eq!(plans.made(), 1);
/// ```
#[derive(Default)]
pub struct Plans {
    last: Mutex<Option<Arc<Saved>>>,
    made: AtomicUsize,
}

impl Plans {
    /// Number of plans made so far.
    #[must_use]
    pub fn made(&self) -> usize {
        self.made.load(Ordering::Relaxed)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Arc<Saved>>> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The saved plan if a new one for these values would be the same.
    pub(super) fn fitting(&self, shape: &Shape, orders: &[Order]) -> Option<Arc<Saved>> {
        let saved = self.lock().clone()?;
        (saved.shape == *shape && saved.orders == orders).then_some(saved)
    }

    pub(super) fn made_one(&self) {
        self.made.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn keep(&self, saved: Arc<Saved>) {
        *self.lock() = Some(saved);
    }
}

impl fmt::Debug for Plans {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Plans").field("made", &self.made()).finish()
    }
}

/// Plans never change a result: settings that differ only here are equal.
impl PartialEq for Plans {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// A plan without the numbers of its run.
pub(super) struct Saved {
    pub shape: Shape,
    pub orders: Vec<Order>,
    pub programs: Arc<[Program; 4]>,
    /// Memory before the first program ran.
    pub memory: Vec<f64>,
    /// Statements per step of a linear circuit, for the program of the whole step.
    pub step: Option<Arc<[Stmt]>>,
}

impl Saved {
    /// Memory for a run with the symbols `head` and the coefficients of `st`.
    pub(super) fn memory(&self, head: &[f64], st: &Stamps) -> Vec<f64> {
        let mut memory = self.memory.clone();
        memory[..head.len()].copy_from_slice(head);
        for (to, v) in memory[head.len()..].iter_mut().zip(numbers(st)) {
            *to = v;
        }
        memory
    }
}

/// What the planner reads besides the pivot order.
#[derive(PartialEq)]
pub(super) struct Shape {
    /// Places of the kinds of symbols, unknowns, settings that decide about several cores.
    pub sizes: Vec<u64>,
    /// Row, column (unknowns; right-hand side: `usize::MAX`), symbol and class of its
    /// coefficient.
    terms: Vec<(usize, usize, u32, u8)>,
}

/// Every entry of the matrix, then of the right-hand side: the order of the planner.
fn entries(st: &Stamps) -> impl Iterator<Item = (usize, usize, &Terms)> {
    let a = st.a.iter().map(|(&(r, c), t)| (r, c, t));
    a.chain(st.b.iter().map(|(&r, t)| (r, usize::MAX, t)))
}

/// Coefficients that get a place of their own, in the order of the planner.
fn numbers(st: &Stamps) -> impl Iterator<Item = f64> + '_ {
    entries(st)
        .flat_map(|(_, _, t)| t.values().copied())
        .filter(|&v| class(v) == 2)
}

/// 0 and 1 have no place in the memory.
fn class(v: f64) -> u8 {
    if v == 0.0 {
        0
    } else if v == 1.0 {
        1
    } else {
        2
    }
}

impl Shape {
    pub(super) fn of(st: &Stamps, sizes: Vec<u64>) -> Self {
        let terms = entries(st)
            .flat_map(|(r, c, t)| t.iter().map(move |(&s, &v)| (r, c, s, class(v))))
            .collect();
        Self { sizes, terms }
    }
}
