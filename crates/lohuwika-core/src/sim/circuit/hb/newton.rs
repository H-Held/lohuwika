// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Newton's method on the harmonic balance equations.
//!
//! The matrix is `Y + U G V'`: `Y` is one sparse matrix per harmonic with the middle of every
//! slope over the period, `G` the rest of the slopes. `G` mixes the harmonics, but it only acts
//! on the currents of the elements whose slope changes. So GMRES solves for these currents, and
//! no matrix of all nodes times all harmonics exists.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use lohuwika_math::complex::Complex;
use lohuwika_math::fft::Plan;

use super::super::ac::CANCELLED;
use super::super::device::Term;
use super::super::{Circuit, Settings};
use super::elements::{conductances, Element, Equations, Law};
use super::gmres;
use crate::error::Result;
use crate::sim::complex_lu::ComplexLu;

/// Newton steps of one try.
pub(super) const STEPS: usize = 100;
/// Those from the operating point; the others start from a transient.
const DIRECT_STEPS: usize = 15;
/// Periods of the transient before the one that is used.
const PERIODS: f64 = 4.0;
/// Largest memory of one solution in bytes.
pub(super) const MEMORY: f64 = 1024.0 * 1024.0 * 1024.0;
/// Most time steps of the transient.
const MOST_TRANSIENT: u64 = 200_000;
/// Relative error of the linear equations far from the solution and near to it.
const ROUGH: f64 = 1e-4;
const FINE: f64 = 1e-7;
/// Part of the tolerances that the last Newton step must stay below.
const LAST: f64 = 1e-3;
/// As [`LAST`], for two steps after each other: a node that only leakage holds while all its diodes
/// block has more rounding.
const STILL: f64 = 0.1;
/// A slope that changes less than this part counts as constant in the matrix.
const CONSTANT: f64 = 1e-7;

/// Samples per period: at least 4 for each of the `2 h + 1` numbers of a signal.
pub(super) fn samples(h: usize) -> usize {
    (4 * (2 * h + 1)).next_power_of_two()
}

/// The samples of the signal with the harmonics `c`.
pub(super) fn wave(plan: &Plan, c: impl Iterator<Item = Complex>) -> Vec<f64> {
    let mut re: Vec<f64> = Vec::new();
    let mut im = Vec::new();
    for c in c {
        re.push(c.re);
        im.push(-c.im);
    }
    let count = samples(re.len() - 1);
    re.resize(count, 0.0);
    im.resize(count, 0.0);
    plan.transform(&mut re, &mut im);
    re
}

/// Why a try has no solution.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Failure {
    /// Last scaled step and its unknown.
    Steps(f64, usize),
    /// No unique solution at this harmonic, with the unknowns that are free.
    Singular(usize, Vec<usize>),
}

/// Values of one element over the period.
struct Values {
    /// Value, extended with the slopes from the limited voltages to the wanted ones.
    value: Vec<f64>,
    /// Slope by each control.
    slopes: Vec<Vec<f64>>,
}

/// An element whose slopes change: index, place and slope without its middle for each such
/// control, largest slope.
type Varying = (usize, Vec<(usize, Vec<f64>)>, f64);

pub(super) struct Solver<'a> {
    circuit: &'a Circuit,
    equations: &'a Equations,
    pub n: usize,
    pub h: usize,
    pub omega: f64,
    /// Right-hand side, harmonic by harmonic.
    rhs: Vec<Complex>,
    /// Times of the samples.
    times: Vec<f64>,
    plan: Plan,
    /// Controls of all elements, and for each element their places in this list.
    used: Vec<usize>,
    place: Vec<Vec<Option<usize>>>,
    /// Entries of the matrix, and those of each linear part, delay and element.
    lu: ComplexLu,
    entries: usize,
    linear_at: Vec<usize>,
    delay_at: Vec<usize>,
    element_at: Vec<Vec<(usize, f64, usize)>>,
    /// Entries of the diagonal, only for the search of free unknowns.
    at: Vec<(usize, usize)>,
    /// Switches closed in the operating point.
    on: &'a [bool],
    tolerance: [f64; 3],
    settings: &'a Settings,
    nodes: usize,
    pub steps: usize,
    /// The tolerances themselves are good enough: for a comparison.
    pub rough: bool,
}

impl<'a> Solver<'a> {
    pub(super) fn new(
        circuit: &'a Circuit,
        equations: &'a Equations,
        settings: &'a Settings,
        (hz, h): (f64, usize),
        rhs: Vec<Complex>,
        on: &'a [bool],
    ) -> Result<Self> {
        let n = rhs.len() / (h + 1);
        let mut index = BTreeMap::new();
        let mut at = Vec::new();
        let mut entry = |row: usize, column: usize| {
            *index.entry((row, column)).or_insert_with(|| {
                at.push((row, column));
                at.len() - 1
            })
        };
        let linear_at = equations.linear.iter().map(|e| entry(e.row, e.column));
        let linear_at = linear_at.collect();
        let delay_at = equations.delays.iter().map(|d| entry(d.0, d.1)).collect();
        let mut used = Vec::new();
        let (mut element_at, mut place) = (Vec::new(), Vec::new());
        for e in &equations.elements {
            let mut own = Vec::new();
            for (control, column) in e.columns.iter().enumerate() {
                let Some(column) = *column else { continue };
                // The conductance of a switch has no slope by its control voltage.
                if e.law != Law::Switch || control < 2 {
                    own.extend(e.rows.iter().map(|r| (entry(r.0, column), r.1, control)));
                }
                used.push(column);
            }
            element_at.push(own);
        }
        used.sort_unstable();
        used.dedup();
        for e in &equations.elements {
            let find = |c: &Option<usize>| c.and_then(|c| used.binary_search(&c).ok());
            place.push(e.columns.iter().map(find).collect());
        }
        let count = samples(h);
        // Not from 0: a source may have another value for the operating point at 0.
        let time = |i: usize| (1.0 + i as f64 / count as f64) / hz;
        Ok(Self {
            circuit,
            equations,
            n,
            h,
            omega: TAU * hz,
            rhs,
            times: (0..count).map(time).collect(),
            plan: Plan::new(count),
            used,
            place,
            lu: ComplexLu::new(n, &at)?,
            entries: at.len(),
            linear_at,
            delay_at,
            element_at,
            at,
            on,
            tolerance: [
                settings.rel_tol,
                settings.abs_of(true),
                settings.abs_of(false),
            ],
            settings,
            nodes: circuit.names.len() - 1,
            steps: 0,
            rough: false,
        })
    }

    /// Frequency of the first harmonic.
    pub(super) fn hz(&self) -> f64 {
        self.omega / TAU
    }

    /// Bytes of the arrays of a solution with `h` harmonics, without the vectors of GMRES.
    pub(super) fn bytes(equations: &Equations, n: usize, h: usize) -> f64 {
        let elements = equations.elements.len() as f64;
        let controls: usize = equations.elements.iter().map(|e| e.columns.len()).sum();
        let controls = controls as f64;
        let harmonics = (h + 1) as f64;
        // Voltages, values, slopes; matrices between the elements; vectors of all unknowns.
        8.0 * samples(h) as f64 * (2.0 * controls + 2.0 * elements)
            + 16.0 * harmonics * elements * controls.min(n as f64)
            + 16.0 * harmonics * 5.0 * n as f64
    }

    fn wave(&self, c: impl Iterator<Item = Complex>) -> Vec<f64> {
        wave(&self.plan, c)
    }

    /// The harmonics of the samples `v`.
    fn harmonics(&self, v: Vec<f64>) -> impl Iterator<Item = Complex> {
        let count = v.len() as f64;
        let mut re = v;
        let mut im = vec![0.0; re.len()];
        self.plan.transform(&mut re, &mut im);
        let part = move |k: usize| {
            if k == 0 {
                Complex::new(re[0] / count, 0.0)
            } else {
                Complex::new(re[k] * (2.0 / count), im[k] * (2.0 / count))
            }
        };
        (0..=self.h).map(part)
    }

    /// Samples of the unknown `column` of the solution `x`.
    fn samples_of(&self, x: &[Complex], column: usize) -> Vec<f64> {
        self.wave((0..=self.h).map(|k| x[k * self.n + column]))
    }

    fn waves(&self, x: &[Complex]) -> Vec<Vec<f64>> {
        self.used.iter().map(|&c| self.samples_of(x, c)).collect()
    }

    /// Voltages of all limiters at the samples of `x`.
    fn junctions(&self, waves: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let mut all = Vec::with_capacity(self.equations.limiters);
        for (e, place) in self.equations.elements.iter().zip(&self.place) {
            for l in &e.limiters {
                let at = |control: usize, i: usize| place[control].map_or(0.0, |p| waves[p][i]);
                let v = (0..self.times.len()).map(|i| at(l.anode, i) - at(l.cathode, i));
                all.push(v.collect());
            }
        }
        all
    }

    /// Controls of `e` at sample `i`.
    fn controls(&self, e: usize, waves: &[Vec<f64>], i: usize, time: f64, out: &mut Vec<f64>) {
        let element = &self.equations.elements[e];
        out.clear();
        for (control, place) in self.place[e].iter().enumerate() {
            out.push(match place {
                Some(p) => waves[*p][i],
                None if element.law == Law::Source => {
                    let terms = &self.circuit.devices[element.device].terms;
                    if terms[control] == Term::Time {
                        time
                    } else {
                        0.0
                    }
                }
                None => 0.0,
            });
        }
    }

    /// Element `e` over the period. `old`: junction voltages of the last step, which change to
    /// the ones used here; `None`: no limits. `true`: a limit was reached.
    fn evaluate(
        &self,
        e: usize,
        waves: &[Vec<f64>],
        mut old: Option<&mut [Vec<f64>]>,
    ) -> (Values, bool) {
        let element = &self.equations.elements[e];
        let d = &self.circuit.devices[element.device];
        let count = self.times.len();
        let width = element.columns.len();
        let mut out = Values {
            value: Vec::with_capacity(count),
            slopes: vec![vec![0.0; count]; width],
        };
        let (mut x, mut slopes, mut limited) = (Vec::new(), vec![0.0; width], false);
        if element.law == Law::Switch {
            let mut control = Vec::with_capacity(count);
            let mut across = Vec::with_capacity(count);
            for i in 0..count {
                self.controls(e, waves, i, 0.0, &mut x);
                across.push(x[0] - x[1]);
                control.push(x[2] - x[3]);
            }
            let (g, _) = conductances(d, &control, self.on[element.device]);
            out.value = g.iter().zip(&across).map(|(g, v)| g * v).collect();
            out.slopes[1] = g.iter().map(|g| -g).collect();
            out.slopes[0] = g;
            return (out, false);
        }
        let mut wanted = Vec::new();
        for i in 0..count {
            self.controls(e, waves, i, self.times[i], &mut x);
            let mut moved = false;
            if let Some(old) = old.as_deref_mut() {
                wanted.clone_from(&x);
                for (l, old) in element
                    .limiters
                    .iter()
                    .zip(&mut old[element.first_limiter..])
                {
                    let new = wanted[l.anode] - wanted[l.cathode];
                    let v = l.limit(new, old[i]);
                    old[i] = v;
                    if v != new {
                        moved = true;
                        let sign = if l.moves == l.anode { 1.0 } else { -1.0 };
                        x[l.moves] += sign * (v - new);
                    }
                }
            }
            let mut value = element.evaluate(self.circuit, &mut x, &mut slopes);
            if moved {
                limited = true;
                for ((slope, wanted), used) in slopes.iter().zip(&wanted).zip(&x) {
                    value += slope * (wanted - used);
                }
            }
            out.value.push(value);
            for (all, slope) in out.slopes.iter_mut().zip(&slopes) {
                all[i] = *slope;
            }
        }
        (out, limited)
    }

    /// `1` for a current, `j k omega` for a charge.
    fn rate(&self, e: &Element, k: usize) -> Complex {
        if e.charge {
            Complex::new(0.0, k as f64 * self.omega)
        } else {
            Complex::ONE
        }
    }

    /// The linear parts and the sources: `Y x - b`.
    fn linear_rest(&self, x: &[Complex]) -> Vec<Complex> {
        let mut rest = vec![Complex::ZERO; x.len()];
        for k in 0..=self.h {
            let s = k as f64 * self.omega;
            let (x, rest) = (&x[k * self.n..], &mut rest[k * self.n..]);
            for e in &self.equations.linear {
                rest[e.row] += Complex::new(e.g, s * e.c) * x[e.column];
            }
            for &(row, column, gain, seconds) in &self.equations.delays {
                rest[row] += self.delay(k, gain, seconds) * x[column];
            }
            for (rest, b) in rest.iter_mut().zip(&self.rhs[k * self.n..(k + 1) * self.n]) {
                *rest -= *b;
            }
        }
        rest
    }

    fn delay(&self, k: usize, gain: f64, seconds: f64) -> Complex {
        let turns = (k as f64 * self.omega / TAU * seconds) % 1.0;
        Complex::polar(gain, -360.0 * turns)
    }

    /// Factors of the matrix of harmonic `k` with the slopes `middle` of each element.
    fn factor(&mut self, k: usize, middle: &[Vec<f64>]) -> std::result::Result<(), Failure> {
        let s = k as f64 * self.omega;
        let mut y = vec![Complex::ZERO; self.entries];
        for (e, at) in self.equations.linear.iter().zip(&self.linear_at) {
            y[*at] += Complex::new(e.g, s * e.c);
        }
        for (&(_, _, gain, seconds), at) in self.equations.delays.iter().zip(&self.delay_at) {
            y[*at] += self.delay(k, gain, seconds);
        }
        for ((e, own), middle) in self
            .equations
            .elements
            .iter()
            .zip(&self.element_at)
            .zip(middle)
        {
            let rate = self.rate(e, k);
            for &(at, sign, control) in own {
                y[at] += rate * (sign * middle[control]);
            }
        }
        match self.lu.factor(&y) {
            Ok(least) if least >= CANCELLED => Ok(()),
            _ => Err(Failure::Singular(k, self.free(&y))),
        }
    }

    /// The unknowns that the matrix `y` leaves free: the largest ones of the solution with a
    /// small part added to the diagonal.
    fn free(&self, y: &[Complex]) -> Vec<usize> {
        let uneven = |k: usize| 1.0 + (k as f64 * 0.618) % 1.0;
        let (n, mut at, mut y) = (self.n, self.at.clone(), y.to_vec());
        for k in 0..n {
            // Not the same everywhere: in a tank the parts of two equal ones cancel.
            let small = Complex::new(1e-13 * uneven(k), 0.0);
            match self.at.iter().position(|&e| e == (k, k)) {
                Some(e) => y[e] += small,
                None => {
                    at.push((k, k));
                    y.push(small);
                }
            }
        }
        let Ok(mut lu) = ComplexLu::new(n, &at) else {
            return Vec::new();
        };
        if lu.factor(&y).is_err() {
            return Vec::new();
        }
        // No special direction.
        let mut x: Vec<Complex> = (0..n).map(|k| Complex::new(uneven(k), 0.0)).collect();
        for _ in 0..3 {
            lu.solve(&mut x);
            let most = x.iter().fold(0.0_f64, |a, x| a.max(x.size()));
            if !(most > 0.0 && most.is_finite()) {
                return Vec::new();
            }
            for x in &mut x {
                *x = *x * (1.0 / most);
            }
        }
        (0..n).filter(|&k| x[k].size() > 0.1).collect()
    }

    /// One Newton step from `x`; `goal`: relative error of the linear equations. Returns the
    /// largest scaled change, its unknown, and whether a junction was limited.
    fn step(
        &mut self,
        x: &mut [Complex],
        old: &mut [Vec<f64>],
        goal: f64,
    ) -> std::result::Result<(f64, usize, bool), Failure> {
        let (n, h) = (self.n, self.h);
        let waves = self.waves(x);
        let mut rest = self.linear_rest(x);
        let mut limited = false;
        let mut middle = Vec::with_capacity(self.equations.elements.len());
        let mut varying: Vec<Varying> = Vec::new();
        for (index, e) in self.equations.elements.iter().enumerate() {
            let (values, moved) = self.evaluate(index, &waves, Some(&mut *old));
            limited |= moved;
            for (k, value) in self.harmonics(values.value).enumerate() {
                let value = value * self.rate(e, k);
                for &(row, sign) in &e.rows {
                    rest[k * n + row] += value * sign;
                }
            }
            let (mut middles, mut parts, mut largest) = (Vec::new(), Vec::new(), 0.0_f64);
            for (control, mut slopes) in values.slopes.into_iter().enumerate() {
                let (low, high) = slopes
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), &s| {
                        (low.min(s), high.max(s))
                    });
                let center = 0.5 * (low + high);
                middles.push(center);
                let place = self.place[index][control];
                if let (Some(place), true) =
                    (place, high - low > CONSTANT * high.abs().max(low.abs()))
                {
                    for s in &mut slopes {
                        *s -= center;
                    }
                    largest = largest.max(high - center);
                    parts.push((place, slopes));
                }
            }
            middle.push(middles);
            if !parts.is_empty() {
                varying.push((index, parts, largest));
            }
        }
        // Controls of these elements.
        let mut places: Vec<usize> = varying
            .iter()
            .flat_map(|v| v.1.iter().map(|p| p.0))
            .collect();
        places.sort_unstable();
        places.dedup();
        let (p, m) = (places.len(), varying.len());
        for (_, parts, _) in &mut varying {
            for part in parts {
                part.0 = places.binary_search(&part.0).unwrap_or(0);
            }
        }
        for r in &mut rest {
            *r = Complex::ZERO - *r;
        }
        // Answer of the controls to the current of each element, per harmonic.
        let mut answers = vec![Complex::ZERO; (h + 1) * p * m];
        let mut column = vec![Complex::ZERO; n];
        for k in 0..=h {
            self.factor(k, &middle)?;
            self.lu.solve(&mut rest[k * n..(k + 1) * n]);
            for (e, (index, _, size)) in varying.iter().enumerate() {
                let element = &self.equations.elements[*index];
                column.fill(Complex::ZERO);
                let rate = self.rate(element, k) * *size;
                for &(row, sign) in &element.rows {
                    column[row] += rate * sign;
                }
                self.lu.solve(&mut column);
                for (c, &place) in places.iter().enumerate() {
                    answers[(k * p + c) * m + e] = column[self.used[place]];
                }
            }
        }
        if m > 0 {
            let width = 2 * h + 1;
            // Currents of the elements from the harmonics of the controls.
            let currents = |controls: &[Complex], out: &mut [f64]| {
                let of = |c: usize| self.wave((0..=h).map(|k| controls[k * p + c]));
                let waves: Vec<_> = (0..p).map(of).collect();
                for ((_, parts, size), out) in varying.iter().zip(out.chunks_exact_mut(width)) {
                    let mut sum = vec![0.0; self.times.len()];
                    for (c, slopes) in parts {
                        for ((sum, s), v) in sum.iter_mut().zip(slopes).zip(&waves[*c]) {
                            *sum += s * v;
                        }
                    }
                    for (k, c) in self.harmonics(sum).enumerate() {
                        out[k] = c.re / size;
                        if k > 0 {
                            out[h + k] = c.im / size;
                        }
                    }
                }
            };
            let coefficient = |w: &[f64], e: usize, k: usize| {
                let w = &w[e * width..];
                Complex::new(w[k], if k > 0 { w[h + k] } else { 0.0 })
            };
            let mut start = Vec::with_capacity((h + 1) * p);
            for k in 0..=h {
                start.extend(places.iter().map(|&c| rest[k * n + self.used[c]]));
            }
            let mut b = vec![0.0; m * width];
            currents(&start, &mut b);
            let apply = |w: &[f64], out: &mut [f64]| {
                let mut controls = vec![Complex::ZERO; (h + 1) * p];
                for k in 0..=h {
                    let own: Vec<_> = (0..m).map(|e| coefficient(w, e, k)).collect();
                    for c in 0..p {
                        let row = &answers[(k * p + c) * m..][..m];
                        let sum = &mut controls[k * p + c];
                        for (a, w) in row.iter().zip(&own) {
                            *sum += *a * *w;
                        }
                    }
                }
                currents(&controls, out);
                for (out, w) in out.iter_mut().zip(w) {
                    *out += w;
                }
            };
            let most = (MEMORY / (8.0 * (m * width) as f64)) as usize;
            let (w, _) = gmres::solve(&b, apply, goal, most.max(1));
            for k in 0..=h {
                self.factor(k, &middle)?;
                column.fill(Complex::ZERO);
                for (e, (index, _, size)) in varying.iter().enumerate() {
                    let element = &self.equations.elements[*index];
                    let current = self.rate(element, k) * coefficient(&w, e, k) * *size;
                    for &(row, sign) in &element.rows {
                        column[row] += current * sign;
                    }
                }
                self.lu.solve(&mut column);
                for (r, c) in rest[k * n..].iter_mut().zip(&column) {
                    *r -= *c;
                }
            }
        }
        let mut worst = (0.0_f64, 0);
        let [relative, volts, amps] = self.tolerance;
        for i in 0..n {
            let (mut change, mut size) = (0.0, 0.0);
            for k in 0..=h {
                change += rest[k * n + i].abs();
                x[k * n + i] += rest[k * n + i];
                size += x[k * n + i].abs();
            }
            let absolute = if i < self.nodes { volts } else { amps };
            let scaled = change / (relative * size + absolute);
            // Also true for a value that is not a number.
            if scaled > worst.0 || scaled.is_nan() {
                worst = (scaled, i);
            }
            if !worst.0.is_finite() {
                return Err(Failure::Steps(f64::INFINITY, i));
            }
        }
        Ok((worst.0, worst.1, limited))
    }

    /// Newton's method from `x` in at most `most` steps. `old`: junction voltages to start from.
    fn run(
        &mut self,
        x: &mut [Complex],
        mut old: Vec<Vec<f64>>,
        most: usize,
    ) -> std::result::Result<(), Failure> {
        let mut last = Failure::Steps(f64::INFINITY, 0);
        let (mut goal, mut close) = (ROUGH, false);
        for _ in 0..most {
            self.steps += 1;
            let (scaled, at, limited) = self.step(x, &mut old, goal)?;
            if self.rough && !limited && scaled <= 1.0 {
                return Ok(());
            }
            if goal == FINE && !limited && (scaled <= LAST || (scaled <= STILL && close)) {
                return Ok(());
            }
            close = goal == FINE && !limited && scaled <= STILL;
            // The last steps have to tell the true distance.
            goal = if scaled < 1.0 && !limited {
                FINE
            } else {
                ROUGH
            };
            last = Failure::Steps(scaled, at);
        }
        Err(last)
    }

    /// The solution from the values `x`, the operating point or one with fewer harmonics.
    pub(super) fn direct(&mut self, x: &mut [Complex]) -> std::result::Result<(), Failure> {
        let old = self.junctions(&self.waves(x));
        self.run(x, old, DIRECT_STEPS)
    }

    /// The solution from the last of some periods of a transient, with the rest of [`STEPS`].
    /// `None`: no transient.
    pub(super) fn settled(
        &mut self,
        x: &mut [Complex],
    ) -> Option<std::result::Result<(), Failure>> {
        let old = self.transient(x)?;
        Some(self.run(x, old, STEPS - self.steps.min(STEPS)))
    }

    /// Values of all unknowns at the time 0, and the switches that are closed then.
    pub(super) fn first(&self, x: &[Complex]) -> (Vec<f64>, Vec<bool>) {
        let sum = |i: usize| (0..=self.h).map(|k| x[k * self.n + i].re).sum();
        let mut on = self.on.to_vec();
        let waves = self.waves(x);
        let mut values = Vec::new();
        for (index, e) in self.equations.elements.iter().enumerate() {
            if e.law == Law::Switch {
                let mut control = |i: usize| {
                    self.controls(index, &waves, i, 0.0, &mut values);
                    values[2] - values[3]
                };
                let control: Vec<f64> = (0..self.times.len()).map(&mut control).collect();
                let d = &self.circuit.devices[e.device];
                on[e.device] = conductances(d, &control, self.on[e.device]).1;
            }
        }
        ((0..self.n).map(sum).collect(), on)
    }

    /// Put the node voltages of the last of [`PERIODS`] periods of a transient into `x`. Returns
    /// the voltages of the junctions.
    fn transient(&self, x: &mut [Complex]) -> Option<Vec<Vec<f64>>> {
        if self.equations.elements.is_empty() {
            return None;
        }
        let count = self.times.len();
        let period = TAU / self.omega;
        let mut settings = self.settings.clone();
        settings.stop = (PERIODS + 1.0) * period;
        settings.max_step = period / 100.0;
        settings.adaptive = true;
        // Only a start value: it may not take forever, nor write files.
        settings.max_steps = Some(MOST_TRANSIENT);
        settings.steplog.clear();
        (settings.pattern, settings.period_cache, settings.shoot) = (None, None, None);
        let run = self.circuit.run(&settings).ok()?;
        let mut waves = vec![Vec::with_capacity(count); self.nodes];
        let mut next = 1;
        for i in 0..count {
            let t = (PERIODS + i as f64 / count as f64) * period;
            while next + 1 < run.samples.len() && run.samples[next].time < t {
                next += 1;
            }
            let (a, b) = (run.samples.get(next - 1)?, run.samples.get(next)?);
            let part = ((t - a.time) / (b.time - a.time)).clamp(0.0, 1.0);
            for (node, wave) in waves.iter_mut().enumerate() {
                let (a, b) = (a.volts[node + 1], b.volts[node + 1]);
                wave.push(a + part * (b - a));
            }
        }
        let used: Vec<Vec<f64>> = self
            .used
            .iter()
            .map(|&c| {
                waves
                    .get(c)
                    .cloned()
                    .unwrap_or_else(|| self.samples_of(x, c))
            })
            .collect();
        // Not from the harmonics: they round off the voltages of the junctions.
        let old = self.junctions(&used);
        for (node, wave) in waves.into_iter().enumerate() {
            for (k, c) in self.harmonics(wave).enumerate() {
                x[k * self.n + node] = c;
            }
        }
        Some(old)
    }

    /// Harmonics of all elements at the solution `x`, without limits, times `j k omega` for a
    /// charge.
    pub(super) fn currents(&self, x: &[Complex]) -> Vec<Vec<Complex>> {
        let waves = self.waves(x);
        let all = self.equations.elements.iter().enumerate();
        all.map(|(index, e)| {
            let (values, _) = self.evaluate(index, &waves, None);
            let harmonics = self.harmonics(values.value).enumerate();
            harmonics.map(|(k, c)| c * self.rate(e, k)).collect()
        })
        .collect()
    }

    /// The first behavioural source whose formula gives other values some periods later.
    pub(super) fn drifting(&self, x: &[Complex]) -> Option<usize> {
        let waves = self.waves(x);
        let (mut now, mut then) = (Vec::new(), Vec::new());
        let step = self.times[1] - self.times[0];
        let period = step * self.times.len() as f64;
        for (index, e) in self.equations.elements.iter().enumerate() {
            let d = &self.circuit.devices[e.device];
            if e.law != Law::Source || !d.terms.contains(&Term::Time) {
                continue;
            }
            let mut slopes = vec![0.0; e.columns.len()];
            for periods in [1.0, 2.0, 5.0, 10.0, 100.0, 1000.0, 10_000.0] {
                let (mut peak, mut change) = (0.0_f64, 0.0_f64);
                for (i, t) in self.times.iter().enumerate() {
                    // Between the samples: edges are often on a sample, where rounding decides.
                    let t = t + 0.37 * step;
                    self.controls(index, &waves, i, t, &mut now);
                    self.controls(index, &waves, i, t + periods * period, &mut then);
                    let now = e.evaluate(self.circuit, &mut now, &mut slopes);
                    let then = e.evaluate(self.circuit, &mut then, &mut slopes);
                    peak = peak.max(now.abs());
                    change = change.max((then - now).abs());
                }
                // A frequency with some rounded digits drifts a little.
                if change > (1e-4 * periods).min(0.3) * peak + 1e-12 {
                    return Some(e.device);
                }
            }
        }
        None
    }

    /// Sample of the largest size, with its sign, of the sum of unknowns times factors, for
    /// notices.
    pub(super) fn peak(&self, x: &[Complex], columns: &[(usize, f64)]) -> f64 {
        let mut wave = vec![];
        for &(column, factor) in columns {
            let samples = self.samples_of(x, column);
            wave.resize(samples.len(), 0.0);
            for (sum, v) in wave.iter_mut().zip(&samples[..]) {
                *sum += factor * v;
            }
        }
        wave.iter()
            .fold(0.0, |a, v| if v.abs() > f64::abs(a) { *v } else { a })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_samples_are_the_next_power_of_two_above_four_per_coefficient() {
        for (h, want) in [(0, 4), (1, 16), (3, 32), (4, 64), (7, 64), (8, 128)] {
            assert_eq!(samples(h), want, "h = {h}");
        }
    }

    #[test]
    fn a_wave_is_the_real_part_of_the_sum_of_its_coefficients() {
        // 1 + 2 cos(t) + 4 sin(t) has c = (1, 2 - 4j).
        let c = [Complex::ONE, Complex::new(2.0, -4.0)];
        let plan = Plan::new(samples(1));
        let got = wave(&plan, c.into_iter());
        assert_eq!(got.len(), 16);
        for (i, v) in got.iter().enumerate() {
            let t = TAU * i as f64 / 16.0;
            let want = 1.0 + 2.0 * lohuwika_math::cos(t) + 4.0 * lohuwika_math::sin(t);
            // FFT of 16 points: a few roundings of values below 7.
            assert!((v - want).abs() < 1e-14, "{i}: {v} {want}");
        }
    }
}
