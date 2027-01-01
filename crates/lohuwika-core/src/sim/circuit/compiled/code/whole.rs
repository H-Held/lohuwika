// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The loops of `run` around the programs as straight-line machine code too (LoHuWiKa#359,
//! #364). `LOHUWIKA_STEP=loops` turns it off.
//!
//! - `step`: whole time step of a linear circuit (companion sources, right-hand side and
//!   solution, new state) in one program, on one core.
//! - `companion`, `currents`: the parts of it before and after the Newton loop.
//! - `residual`: [`residual_holds`](super::super::run) of one circuit; with several cores
//!   one routine per core ([`Residuals`]).
//! - `error`: largest scaled difference to the predictor.
//!
//! Same IEEE operations in the same order as the loops, so the same bits. Left out are only
//! operations that cannot change a result: `x - 0`, `1 * x`, the product with an error weight
//! of 0.

use super::super::Compiled;
use super::{Slot, Stmt};
use crate::sim::sparse_lu::PIVOT_MIN;
use std::collections::BTreeMap;
use std::ops::Range;

/// Argument of every routine: vectors, then numbers in pairs.
#[derive(Clone)]
#[repr(C, align(16))]
struct Frame {
    /// Memory, `x`, `x2`, `x3`, capacitor currents, new `x`, new currents, unused.
    at: [*mut f64; 8],
    k: [[f64; 2]; 19],
}

const M: usize = 0;
const X: usize = 1;
const X2: usize = 2;
const X3: usize = 3;
const I: usize = 4;
const OX: usize = 5;
const OI: usize = 6;

/// Numbers of the frame.
const ABS: usize = 0;
const TINY: usize = 1;
const MISS: usize = 2;
const LIMIT: usize = 3;
const L0: usize = 4;
const L1: usize = 5;
const L2: usize = 6;
const REL: usize = 7;
/// Absolute tolerances: two nodes, node and current, two currents.
const TOL: usize = 8;
/// Error weights (1, 0) and (0, 1).
const LEFT: usize = 11;
const RIGHT: usize = 12;
const CA: usize = 13;
const TRAP: usize = 14;
const NEG_CA: usize = 15;
/// Results of `error`.
const TOP: usize = 16;
/// Largest finite number.
const FINITE: usize = 18;

// Instructions: mandatory prefix and opcode.
const ONE: u8 = 0xf2;
const TWO: u8 = 0x66;
const LOAD: u8 = 0x10;
const STORE: u8 = 0x11;
const COPY: u8 = 0x28;
const AND: u8 = 0x54;
const OR: u8 = 0x56;
const XOR: u8 = 0x57;
const ADD: u8 = 0x58;
const MUL: u8 = 0x59;
const SUB: u8 = 0x5c;
const MIN: u8 = 0x5d;
const DIV: u8 = 0x5e;
const MAX: u8 = 0x5f;
const CMP: u8 = 0xc2;
const NOT_LESS: u8 = 5;
const NOT_LESS_EQUAL: u8 = 6;

/// The first argument: `rcx` on Windows, `rdi` else.
const ARG: u8 = if cfg!(windows) { 1 } else { 7 };
/// Holds the frame; the argument register gets the memory, as [`super::x64::encode`] wants it.
const FRAME: u8 = 0;

/// An operand in memory: register and byte distance.
type At = (u8, usize);

/// Assembler. All registers used are volatile in both calling conventions.
struct Asm {
    code: Vec<u8>,
    /// Values behind every pointer of the frame.
    len: [usize; 7],
    /// Register of every pointer; `None`: not loaded.
    reg: [Option<u8>; 7],
    /// An index beyond its vector, or a distance beyond 31 bits.
    bad: bool,
}

impl Asm {
    fn new(len: [usize; 7], needs: &[(usize, u8)]) -> Self {
        let mut a = Self {
            code: vec![0x48, 0x89, 0xc0 | ARG << 3 | FRAME], // mov rax, arg
            len,
            reg: [None; 7],
            bad: false,
        };
        for &(which, r) in needs {
            a.pointer(which, r);
        }
        // Last: overwrites the argument.
        a.pointer(M, ARG);
        a
    }
    /// `mov r, [rax + 8 * which]`
    fn pointer(&mut self, which: usize, r: u8) {
        let rex = 0x48 | (r >> 3) << 2;
        let at = (which * 8) as u8;
        self.code
            .extend([rex, 0x8b, 0x40 | (r & 7) << 3 | FRAME, at]);
        self.reg[which] = Some(r);
    }
    /// `count` values from index `i` of a vector.
    fn at(&mut self, which: usize, i: usize, count: usize) -> At {
        self.bad |= i + count > self.len[which] || i > (i32::MAX as usize) / 8 - 2;
        let Some(r) = self.reg[which] else {
            self.bad = true;
            return (FRAME, 0);
        };
        (r, i * 8)
    }
    fn m(&mut self, s: Slot) -> At {
        self.at(M, s as usize, 1)
    }
    fn op(&mut self, prefix: u8, op: u8, xmm: u8, (base, at): At) {
        self.code.push(prefix);
        if base > 7 {
            self.code.push(0x41);
        }
        let modrm = xmm << 3 | (base & 7);
        self.code.extend([0x0f, op]);
        if at < 128 {
            self.code.extend([0x40 | modrm, at as u8]);
        } else {
            self.code.push(0x80 | modrm);
            self.code.extend((at as u32).to_le_bytes());
        }
    }
    fn regs(&mut self, prefix: u8, op: u8, to: u8, from: u8) {
        self.code.extend([prefix, 0x0f, op, 0xc0 | to << 3 | from]);
    }
    /// `xmm = x[a] - x[b]`
    fn across(&mut self, xmm: u8, x: usize, a: usize, b: usize) {
        let at = self.at(x, a, 1);
        self.op(ONE, LOAD, xmm, at);
        if b != 0 {
            let at = self.at(x, b, 1);
            self.op(ONE, SUB, xmm, at);
        }
    }
    fn end(mut self) -> Option<Routine> {
        self.code.push(0xc3);
        if self.bad {
            return None;
        }
        Routine::new(&self.code)
    }
}

/// Place of a number of the frame.
fn k(i: usize) -> At {
    (FRAME, std::mem::offset_of!(Frame, k) + 16 * i)
}

/// Numbers that are neither 1 nor in the memory yet, appended to it.
struct Numbers<'a> {
    memory: &'a mut Vec<f64>,
    known: BTreeMap<u64, Slot>,
}

impl Numbers<'_> {
    fn slot(&mut self, v: f64) -> Slot {
        let memory = &mut *self.memory;
        *self.known.entry(v.to_bits()).or_insert_with(|| {
            memory.push(v);
            memory.len() as Slot - 1
        })
    }
}

/// `slot = g v + trap i` per capacitor, `slot = -ca flux - trap v` per inductor.
fn companion(a: &mut Asm, c: &Compiled<'_>, henry: &[Vec<Slot>]) {
    a.op(TWO, LOAD, 5, k(TRAP));
    a.op(TWO, LOAD, 4, k(NEG_CA));
    for (n, cap) in c.caps.iter().enumerate() {
        a.across(0, X, cap.a, cap.b);
        let g = a.m(cap.g as Slot);
        a.op(ONE, MUL, 0, g);
        let i = a.at(I, n, 1);
        a.op(ONE, LOAD, 1, i);
        a.regs(ONE, MUL, 1, 5);
        a.regs(ONE, ADD, 0, 1);
        let to = a.m(cap.slot as Slot);
        a.op(ONE, STORE, 0, to);
    }
    for (l, henry) in c.inductors.iter().zip(henry) {
        for (n, (&(_, i), &h)) in l.flux.iter().zip(henry).enumerate() {
            let to = u8::from(n > 0);
            let (x, h) = (a.at(X, i, 1), a.m(h));
            a.op(ONE, LOAD, to, x);
            a.op(ONE, MUL, to, h);
            if n > 0 {
                a.regs(ONE, ADD, 0, 1);
            }
        }
        a.regs(ONE, MUL, 0, 4);
        a.across(1, X, l.a, l.b);
        a.regs(ONE, MUL, 1, 5);
        a.regs(ONE, SUB, 0, 1);
        let to = a.m(l.slot as Slot);
        a.op(ONE, STORE, 0, to);
    }
}

/// New capacitor currents `g (v - v0) - trap i`.
fn currents(a: &mut Asm, c: &Compiled<'_>) {
    a.op(TWO, LOAD, 5, k(TRAP));
    for (n, cap) in c.caps.iter().enumerate() {
        a.across(0, OX, cap.a, cap.b);
        a.across(1, X, cap.a, cap.b);
        a.regs(ONE, SUB, 0, 1);
        let g = a.m(cap.g as Slot);
        a.op(ONE, MUL, 0, g);
        let i = a.at(I, n, 1);
        a.op(ONE, LOAD, 1, i);
        a.regs(ONE, MUL, 1, 5);
        a.regs(ONE, SUB, 0, 1);
        let to = a.at(OI, n, 1);
        a.op(ONE, STORE, 0, to);
    }
}

/// Returns 0 when the equations `rows` hold.
fn residual(
    a: &mut Asm,
    c: &Compiled<'_>,
    coef: &dyn Fn(f64) -> Slot,
    rows: Range<usize>,
) -> Option<()> {
    let check = &c.check;
    let end = |r: usize| {
        check
            .rows
            .get(r)
            .map_or((0, 0), |e| (e.0 as usize, e.1 as usize))
    };
    let (mut i, mut j) = rows.start.checked_sub(1).map_or((0, 0), end);
    let last = rows.end.checked_sub(1).map_or(0, |r| end(r).0);
    // Largest coefficient of the matrix: per symbol only its largest factor counts.
    let mut factor: BTreeMap<Slot, f64> = BTreeMap::new();
    for &(v, s, _) in &check.matrix[i..last.max(i)] {
        let f = factor.entry(s).or_insert(0.0);
        *f = f.max(v.abs());
    }
    if factor.remove(&0).is_some_and(|v| v >= 1.0 / PIVOT_MIN) {
        return None;
    }
    a.op(TWO, LOAD, 5, k(ABS));
    for r in [0, 1, 3] {
        a.regs(TWO, XOR, r, r);
    }
    for ((&s, &f), top) in factor.iter().zip([0, 1, 3].into_iter().cycle()) {
        let from = a.m(s);
        a.op(ONE, LOAD, 2, from);
        if f != 1.0 {
            let f = a.m(coef(f));
            a.op(ONE, MUL, 2, f);
        }
        a.regs(TWO, AND, 2, 5);
        a.regs(ONE, MAX, 2, top);
        a.regs(TWO, COPY, top, 2);
    }
    a.regs(ONE, MAX, 0, 1);
    a.regs(ONE, MAX, 0, 3);
    a.op(ONE, CMP, 0, k(LIMIT));
    a.code.push(NOT_LESS);
    a.regs(TWO, COPY, 4, 0);
    for &(matrix, rhs) in &check.rows[rows] {
        let (matrix, rhs) = (matrix as usize, rhs as usize);
        a.regs(TWO, XOR, 0, 0);
        a.op(ONE, LOAD, 1, k(TINY));
        let summands = check.rhs[j..rhs].iter().map(|r| (r, false));
        for (&(v, s, col), entry) in
            summands.chain(check.matrix[i..matrix].iter().map(|r| (r, true)))
        {
            // `v = coefficient * m[s] (* x[col])`, the sign goes into the sum.
            let mut first = true;
            let mut times = |a: &mut Asm, at: At| {
                a.op(ONE, if first { LOAD } else { MUL }, 2, at);
                first = false;
            };
            if s != 0 || (v.abs() == 1.0 && !entry) {
                let at = a.m(s);
                times(a, at);
            }
            if v.abs() != 1.0 {
                let at = a.m(coef(v.abs()));
                times(a, at);
            }
            if entry {
                let at = a.at(M, check.x + col as usize, 1);
                times(a, at);
            }
            a.regs(ONE, if (v < 0.0) == entry { ADD } else { SUB }, 0, 2);
            a.regs(TWO, AND, 2, 5);
            a.regs(ONE, ADD, 1, 2);
        }
        (i, j) = (matrix, rhs);
        a.op(ONE, MUL, 1, k(MISS));
        // An infinite summand makes both sides infinite: it must not hold.
        a.op(ONE, MIN, 1, k(FINITE));
        a.regs(TWO, AND, 0, 5);
        a.regs(ONE, CMP, 0, 1);
        a.code.push(NOT_LESS_EQUAL);
        a.regs(TWO, OR, 4, 0);
    }
    // eax = sign bits of xmm4; the upper one is a copy of a zero register.
    a.regs(TWO, 0x50, 0, 4);
    Some(())
}

/// Largest `|y - xp| / (tolerance + rel |y|)` of the unknowns with weight 1, two at a time.
fn error(a: &mut Asm, c: &Compiled<'_>) {
    a.regs(TWO, XOR, 3, 3);
    a.regs(TWO, XOR, 4, 4);
    a.op(TWO, LOAD, 5, k(ABS));
    let mut top = 3;
    for pair in 0..c.n.div_ceil(2) {
        // The last pair of an odd number repeats one unknown.
        let u = (2 * pair).min(c.n - 2);
        let weight = [c.lte[u] != 0.0, c.lte[u + 1] != 0.0];
        if weight == [false, false] {
            continue;
        }
        let i = u + 1;
        for (n, (x, l)) in [(X, L0), (X2, L1), (X3, L2)].into_iter().enumerate() {
            let to = u8::from(n > 0);
            let from = a.at(x, i, 2);
            a.op(TWO, LOAD, to, from);
            a.op(TWO, MUL, to, k(l));
            if n > 0 {
                a.regs(TWO, ADD, 0, 1);
            }
        }
        let y = a.at(OX, i, 2);
        a.op(TWO, LOAD, 1, y);
        a.regs(TWO, COPY, 2, 1);
        a.regs(TWO, SUB, 2, 0);
        a.regs(TWO, AND, 2, 5);
        a.regs(TWO, AND, 1, 5);
        a.op(TWO, MUL, 1, k(REL));
        a.op(
            TWO,
            ADD,
            1,
            k(TOL + usize::from(i > c.nodes) + usize::from(i + 1 > c.nodes)),
        );
        a.regs(TWO, DIV, 2, 1);
        if weight != [true, true] {
            a.op(TWO, MUL, 2, k(if weight[0] { LEFT } else { RIGHT }));
        }
        a.regs(TWO, MAX, 2, top);
        a.regs(TWO, COPY, top, 2);
        top = 7 - top;
    }
    a.op(TWO, STORE, 3, k(TOP));
    a.op(TWO, STORE, 4, k(TOP + 1));
}

/// Vectors of one step: old `x` and capacitor currents, new ones.
pub(in super::super) struct Vectors<'a> {
    pub x: &'a [f64],
    pub i: &'a [f64],
    pub new_x: &'a mut [f64],
    pub new_i: &'a mut [f64],
}

/// The routines and the frame of one circuit.
pub(in super::super) struct Whole {
    frame: Frame,
    /// Lengths the code was checked against.
    len: [usize; 7],
    routines: Routines,
    /// Slots of the coefficients in the memory.
    known: BTreeMap<u64, Slot>,
}

/// The residual check in parts, one per core.
pub(in super::super) struct Residuals {
    /// Vectors empty: every call has its own copy.
    k: [[f64; 2]; 19],
    /// Memory the code was checked against.
    length: usize,
    parts: Vec<(Range<usize>, Routine)>,
}

impl Residuals {
    /// The equations `rows` hold at the solution in the memory; `None` without a routine for
    /// exactly these rows.
    ///
    /// # Safety
    /// `memory` points to `length` values that nobody writes during the call.
    pub(in super::super) unsafe fn hold(
        &self,
        rows: &Range<usize>,
        memory: *mut f64,
        length: usize,
    ) -> Option<bool> {
        let (_, routine) = self.parts.iter().find(|p| p.0 == *rows)?;
        assert!(length >= self.length, "memory of a routine too short");
        let mut frame = Frame {
            at: [std::ptr::null_mut(); 8],
            k: self.k,
        };
        frame.at[M] = memory;
        // SAFETY: `Asm::at` checked every index of the routine against `self.length`; it only
        // reads the memory (caller), no other vector and the numbers of its own frame.
        Some(unsafe { routine.run(&mut frame) } & 1 == 0)
    }
}

struct Routines {
    step: Option<Routine>,
    companion: Routine,
    currents: Routine,
    residual: Routine,
    error: Routine,
}

impl Whole {
    /// `step`: statements of the program per step. `None`: not for this circuit or system.
    pub(in super::super) fn new(c: &mut Compiled<'_>, step: Option<&[Stmt]>) -> Option<Self> {
        let curved = c.inductors.iter().any(|l| l.curve.is_some());
        let weights = c.lte.iter().all(|&w| w == 0.0 || w == 1.0);
        if curved || !weights || c.basis.is_some() || c.n < 2 {
            return None;
        }
        let mut memory = std::mem::take(&mut c.memory);
        let mut numbers = Numbers {
            memory: &mut memory,
            known: BTreeMap::new(),
        };
        let henry: Vec<Vec<Slot>> = (c.inductors.iter())
            .map(|l| l.flux.iter().map(|&(h, _)| numbers.slot(h)).collect())
            .collect();
        for &(v, ..) in c.check.rhs.iter().chain(&c.check.matrix) {
            numbers.slot(v.abs());
        }
        let known = numbers.known;
        c.memory = memory;
        let coef = |v: f64| known.get(&v.to_bits()).copied().unwrap_or(Slot::MAX);
        let (x, i) = (c.n + 1, c.caps.len());
        let len = [c.memory.len(), x, x, x, i, x, i];
        let all = [(X, 2), (I, 8), (OX, 9), (OI, 10)];
        let part = |write: &dyn Fn(&mut Asm)| {
            let mut a = Asm::new(len, &all);
            write(&mut a);
            a.end()
        };
        let whole = |code: &[Stmt]| {
            let mut a = Asm::new(len, &all);
            companion(&mut a, c, &henry);
            a.code.extend(statements(code, len[M])?);
            for u in 0..c.n.div_ceil(2) {
                let u = (2 * u).min(c.n - 2);
                let from = a.at(M, c.at[3] + u, 2);
                a.op(TWO, LOAD, 0, from);
                let to = a.at(OX, u + 1, 2);
                a.op(TWO, STORE, 0, to);
            }
            currents(&mut a, c);
            a.end()
        };
        let mut a = Asm::new(len, &[]);
        residual(&mut a, c, &coef, 0..c.n)?;
        let residual = a.end()?;
        let mut a = Asm::new(len, &[(X, 2), (X2, 8), (OX, 9), (X3, 10)]);
        error(&mut a, c);
        let error = a.end()?;
        let mut frame = Frame {
            at: [std::ptr::null_mut(); 8],
            k: [[0.0; 2]; 19],
        };
        frame.k[ABS] = [f64::from_bits(!(1 << 63)); 2];
        frame.k[TINY] = [1e-30; 2];
        frame.k[MISS] = [super::super::run::RESIDUAL_MAX; 2];
        frame.k[LIMIT] = [1.0 / PIVOT_MIN; 2];
        frame.k[REL] = [c.cfg.rel_tol; 2];
        let (volt, amp) = (c.cfg.abs_of(true), c.cfg.abs_of(false));
        frame.k[TOL] = [volt; 2];
        frame.k[TOL + 1] = [volt, amp];
        frame.k[TOL + 2] = [amp; 2];
        frame.k[LEFT] = [1.0, 0.0];
        frame.k[RIGHT] = [0.0, 1.0];
        frame.k[FINITE] = [f64::MAX; 2];
        Some(Self {
            frame,
            len,
            routines: Routines {
                step: step.and_then(whole),
                companion: part(&|a| companion(a, c, &henry))?,
                currents: part(&|a| currents(a, c))?,
                residual,
                error,
            },
            known,
        })
    }

    /// The residual check in parts of these rows; `None` if one part has no routine.
    pub(in super::super) fn residuals(
        &self,
        c: &Compiled<'_>,
        parts: impl Iterator<Item = Range<usize>>,
    ) -> Option<Residuals> {
        let coef = |v: f64| self.known.get(&v.to_bits()).copied().unwrap_or(Slot::MAX);
        let parts = parts.map(|rows| {
            let mut a = Asm::new(self.len, &[]);
            residual(&mut a, c, &coef, rows.clone())?;
            Some((rows, a.end()?))
        });
        Some(Residuals {
            k: self.frame.k,
            length: self.len[M],
            parts: parts.collect::<Option<_>>()?,
        })
    }

    /// The circuit has a program for the whole step.
    pub(in super::super) fn steps(&self) -> bool {
        self.routines.step.is_some()
    }

    fn call(
        &mut self,
        which: fn(&Routines) -> Option<&Routine>,
        vectors: [(*mut f64, usize); 7],
    ) -> u32 {
        for ((at, (v, len)), need) in self.frame.at.iter_mut().zip(vectors).zip(self.len) {
            assert!(v.is_null() || len >= need, "vector of a routine too short");
            *at = v;
        }
        let frame: *mut Frame = &mut self.frame;
        // SAFETY: `Asm::at` checked every index of the routine against `self.len`, and the
        // vectors are at least that long (above). The callers below give every vector their
        // routine loads, and a mutable one where it writes. The frame has the place for the
        // numbers and results.
        which(&self.routines).map_or(0, |r| unsafe { r.run(frame) })
    }

    fn stepping(
        &mut self,
        which: fn(&Routines) -> Option<&Routine>,
        m: &mut [f64],
        v: Vectors<'_>,
        (ca, trap): (f64, f64),
    ) {
        self.frame.k[CA] = [ca; 2];
        self.frame.k[NEG_CA] = [-ca; 2];
        self.frame.k[TRAP] = [trap; 2];
        let none = (std::ptr::null_mut(), 0);
        self.call(
            which,
            [
                (m.as_mut_ptr(), m.len()),
                (v.x.as_ptr().cast_mut(), v.x.len()),
                none,
                none,
                (v.i.as_ptr().cast_mut(), v.i.len()),
                (v.new_x.as_mut_ptr(), v.new_x.len()),
                (v.new_i.as_mut_ptr(), v.new_i.len()),
            ],
        );
    }

    /// Whole step of a linear circuit; only when [`steps`](Self::steps).
    pub(in super::super) fn step(&mut self, m: &mut [f64], v: Vectors<'_>, rule: (f64, f64)) {
        self.stepping(|w| w.step.as_ref(), m, v, rule);
    }
    /// Companion sources of capacitors and inductors.
    pub(in super::super) fn companion(&mut self, m: &mut [f64], v: Vectors<'_>, rule: (f64, f64)) {
        self.stepping(|w| Some(&w.companion), m, v, rule);
    }
    /// Capacitor currents of the new solution.
    pub(in super::super) fn currents(&mut self, m: &mut [f64], v: Vectors<'_>, rule: (f64, f64)) {
        self.stepping(|w| Some(&w.currents), m, v, rule);
    }
    /// Every equation holds, see `residual_holds`.
    pub(in super::super) fn holds(&mut self, m: &mut [f64]) -> bool {
        let none = (std::ptr::null_mut(), 0);
        let m = (m.as_mut_ptr(), m.len());
        self.call(
            |w| Some(&w.residual),
            [m, none, none, none, none, none, none],
        ) & 1
            == 0
    }
    /// Largest scaled difference of `y` to `l[0] x[0] + l[1] x[1] + l[2] x[2]`.
    pub(in super::super) fn error(&mut self, y: &[f64], x: [&[f64]; 3], l: [f64; 3]) -> f64 {
        for (k, l) in l.into_iter().enumerate() {
            self.frame.k[L0 + k] = [l; 2];
        }
        let none = (std::ptr::null_mut(), 0);
        let [x, x2, x3] = x.map(|x| (x.as_ptr().cast_mut(), x.len()));
        let y = (y.as_ptr().cast_mut(), y.len());
        self.call(|w| Some(&w.error), [none, x, x2, x3, none, y, none]);
        let top = [self.frame.k[TOP], self.frame.k[TOP + 1]];
        top.into_iter().flatten().fold(0.0, f64::max)
    }
}

macro_rules! on_x64 {
    ($($item:item)*) => {$(
        #[cfg(all(target_arch = "x86_64", target_pointer_width = "64",
            any(windows, target_os = "linux", target_os = "macos", target_os = "freebsd")))]
        $item
    )*};
}
macro_rules! elsewhere {
    ($($item:item)*) => {$(
        #[cfg(not(all(target_arch = "x86_64", target_pointer_width = "64",
            any(windows, target_os = "linux", target_os = "macos", target_os = "freebsd"))))]
        $item
    )*};
}

on_x64! {
    struct Routine(super::x64::Native);

    impl Routine {
        fn new(code: &[u8]) -> Option<Self> {
            super::x64::Native::of(code, 0).map(Self)
        }
        /// # Safety
        /// The code is a routine of this module and the vectors of `frame` are as long as
        /// the lengths it was checked against.
        unsafe fn run(&self, frame: *mut Frame) -> u32 {
            // SAFETY: as above; the code follows the C calling convention with one argument.
            unsafe { self.0.call(frame.cast()) }
        }
    }

    /// Machine code of the statements without the return; `None`: an index beyond `size`.
    fn statements(code: &[Stmt], size: usize) -> Option<Vec<u8>> {
        super::Table::new(code, size)?;
        let mut o = super::x64::encode(code);
        o.pop();
        Some(o)
    }
}

elsewhere! {
    struct Routine(std::convert::Infallible);

    impl Routine {
        fn new(_: &[u8]) -> Option<Self> {
            None
        }
        /// # Safety
        /// Never called: there is no routine.
        unsafe fn run(&self, _: *mut Frame) -> u32 {
            match self.0 {}
        }
    }

    fn statements(_: &[Stmt], _: usize) -> Option<Vec<u8>> {
        None
    }
}
