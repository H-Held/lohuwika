// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Cores that share the work of one time step. The main thread leads and takes part 0; the
//! others wait in a loop for the next job, because a job takes only microseconds.
//!
//! Every value has one writer and one fixed order of operations, so the number of cores never
//! changes a bit of the result.

#![allow(unsafe_code)] // one memory for all cores, see `Frame`

use super::code::{Program, Stmt};
use super::devices::Devices;
use super::lu::ITER;
use super::split::{cost, span, split, Split};
use crate::error::Error;
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

/// Cost of two meetings of all cores, in the unit of [`cost`].
const SHARING_COST: usize = 2000;

/// What the team does next.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Job {
    Stop,
    /// First parts of a program.
    First(usize),
    /// Last parts of a program.
    Last(usize),
    /// Devices, then the first parts of the Newton program.
    Devices,
    /// Last parts of the Newton program, then the largest junction move.
    Solved,
    /// Largest junction move alone, after a solution by the general solver.
    Moved,
    /// Residuals.
    Exact,
    /// Charges of an accepted point.
    Charges,
}

/// Inputs of a job. The leader sets them while all others wait.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub memory: *mut f64,
    pub length: usize,
    /// Newton start or accepted point, ground first.
    pub x: *const f64,
    pub x_len: usize,
    pub ca: f64,
    pub trap: f64,
    /// Charges and their currents at the last and at the new point.
    pub q0: *const f64,
    pub iq0: *const f64,
    pub q: *mut f64,
    pub iq: *mut f64,
}

impl Frame {
    /// No memory, no point, no charges.
    pub const EMPTY: Self = Self {
        memory: std::ptr::null_mut(),
        length: 0,
        x: std::ptr::null(),
        x_len: 0,
        ca: 0.0,
        trap: 0.0,
        q0: std::ptr::null(),
        iq0: std::ptr::null(),
        q: std::ptr::null_mut(),
        iq: std::ptr::null_mut(),
    };
}

/// Where the memory has what a part reads and writes.
pub(super) struct Places {
    /// Slot of the first conductance.
    pub g: usize,
    /// Slot of the first companion current.
    pub j: usize,
    /// Slot of unknown 0.
    pub x: usize,
    /// Number of unknowns.
    pub n: usize,
    /// Number of junctions.
    pub ne: usize,
    /// Number of MOSFETs.
    pub nm: usize,
}

/// Work of one core.
pub(super) struct Part {
    first: [Option<Program>; 4],
    last: [Option<Program>; 4],
    devices: Devices,
    /// Number of the first junction, MOSFET and charge.
    from: [usize; 3],
    g: Vec<f64>,
    j: Vec<f64>,
    q0: Vec<f64>,
    iq0: Vec<f64>,
    rows: std::ops::Range<usize>,
}

/// A value on its own cache lines.
#[repr(align(128))]
struct Alone<T>(T);

pub(super) struct Team {
    size: usize,
    round: Alone<AtomicUsize>,
    ready: Alone<AtomicUsize>,
    finished: Alone<AtomicUsize>,
    failed: AtomicBool,
    /// Panic text of the first core that failed (LoHuWiKa#204 R3).
    failure: Mutex<Option<String>>,
    /// Largest junction move, as bits: it is never negative or NaN, so the bits sort like the
    /// numbers.
    moved: AtomicU64,
    missed: AtomicBool,
    job: UnsafeCell<(Job, Frame)>,
}

// SAFETY: `job` is written only by the leader while every other core waits for `round`, and
// read after the change of `round` was seen (Release / Acquire). The leader writes it again
// only after the `finished` increment of every other core (AcqRel / Acquire), which follows
// its read. The pointers of a `Frame` stay valid until `all` returns, also when a core panics:
// `all` returns or unwinds only after every other core is back (`Settle`).
unsafe impl Sync for Team {}

struct SendPart<'a>(&'a mut Part);
// SAFETY: a part owns all its data; the machine code pages are read only.
unsafe impl Send for SendPart<'_> {}

/// Marks the team as failed when a core leaves by a panic, so that nobody waits forever.
/// A worker (`worker` true) also counts itself finished for the present round, once: the
/// leader waits for that before it gives up the memory of the job. A worker that already
/// counted itself for this round (its job done, then the failure of another core seen while
/// waiting) does not count again (LoHuWiKa#204: counting twice let the leader free the memory
/// while a third core still worked in it).
struct Guard<'a> {
    team: &'a Team,
    done: bool,
    worker: bool,
    /// Round whose job this worker has counted as finished.
    counted: usize,
}
impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.team.failed.store(true, Ordering::Release);
            // The leader starts no new round once a core failed: `round` is the round the
            // leader waits for.
            if self.worker && self.team.round.0.load(Ordering::Acquire) != self.counted {
                self.team.finished.0.fetch_add(1, Ordering::AcqRel);
            }
        }
    }
}

/// Follow-up panic of a core that sees the failure of another one.
const FAILED: &str = "a core of the solver failed";

/// Text of a panic payload.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_owned())
}

/// In `all`: when the leader leaves by a panic, it first marks the team failed and waits until
/// every other core is back, so that no core still works in memory the unwinding frees.
struct Settle<'a>(&'a Team, bool);
impl Drop for Settle<'_> {
    fn drop(&mut self) {
        if !self.1 {
            self.0.failed.store(true, Ordering::Release);
            self.0.settle();
        }
    }
}

impl Team {
    pub(super) fn new(size: usize) -> Self {
        Self {
            size,
            round: Alone(AtomicUsize::new(0)),
            ready: Alone(AtomicUsize::new(0)),
            finished: Alone(AtomicUsize::new(0)),
            failed: AtomicBool::new(false),
            failure: Mutex::new(None),
            moved: AtomicU64::new(0),
            missed: AtomicBool::new(false),
            job: UnsafeCell::new((Job::Stop, Frame::EMPTY)),
        }
    }

    /// Panic text of the first core that failed. Nobody panics while holding the lock, so a
    /// poisoned lock still holds a whole value.
    fn first_failure(&self) -> std::sync::MutexGuard<'_, Option<String>> {
        self.failure
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Wait for `done`; panics when a core failed.
    fn wait(&self, done: impl Fn() -> bool) {
        self.wait_until(done, true);
    }

    /// Wait until every other core has finished the job, also after a failure.
    fn settle(&self) {
        let back = || self.finished.0.load(Ordering::Acquire) >= self.size - 1;
        self.wait_until(back, false);
    }

    fn wait_until(&self, done: impl Fn() -> bool, check: bool) {
        let mut turns = 0_u32;
        while !done() {
            assert!(!(check && self.failed.load(Ordering::Acquire)), "{FAILED}");
            turns += 1;
            if turns < 20_000 {
                std::hint::spin_loop();
            } else if turns < 200_000 {
                std::thread::yield_now();
            } else {
                // Long waits: one core runs alone after the trial in `run` (LoHuWiKa#008), the
                // others must not keep their cores busy.
                std::thread::sleep(std::time::Duration::from_micros(100));
            }
        }
    }

    /// Wait until every core has come here.
    fn meet(&self) {
        let k = self.ready.0.fetch_add(1, Ordering::AcqRel) + 1;
        let goal = k.div_ceil(self.size) * self.size;
        self.wait(|| self.ready.0.load(Ordering::Acquire) >= goal);
    }

    pub(super) fn largest_move(&self) -> f64 {
        f64::from_bits(self.moved.load(Ordering::Relaxed))
    }

    pub(super) fn exact(&self) -> bool {
        !self.missed.load(Ordering::Relaxed)
    }

    /// [`Self::run`], with a panic of any core as `Error::Solver` (LoHuWiKa#008): the leader
    /// stops waiting when a core fails, then every thread is joined.
    pub(super) fn run_guarded<T>(
        &self,
        parts: &mut [Part],
        work: &(dyn Fn(Job, &mut Part, &Frame) + Sync),
        lead: impl FnOnce(&mut Part) -> T,
    ) -> Result<T, Error> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.run(parts, work, lead)))
            .map_err(|payload| {
                // The first core that failed; the leader's own text when it failed first.
                let first = self.first_failure().take();
                let text = first.unwrap_or_else(|| panic_text(&*payload));
                Error::Solver(format!("{FAILED}: {text}"))
            })
    }

    /// Run `lead` while the other parts wait for jobs on their own cores.
    fn run<T>(
        &self,
        parts: &mut [Part],
        work: &(dyn Fn(Job, &mut Part, &Frame) + Sync),
        lead: impl FnOnce(&mut Part) -> T,
    ) -> T {
        let (own, others) = parts.split_at_mut(1);
        std::thread::scope(|scope| {
            for part in others {
                let part = SendPart(part);
                scope.spawn(move || {
                    let SendPart(part) = { part };
                    let mut seen = 0;
                    let mut guard = Guard {
                        team: self,
                        done: false,
                        worker: true,
                        counted: 0,
                    };
                    // A panic ends here, so that its text is kept; the guard then marks the
                    // team failed and counts this core.
                    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| loop {
                        self.wait(|| self.round.0.load(Ordering::Acquire) != seen);
                        seen = self.round.0.load(Ordering::Acquire);
                        // SAFETY: see `Sync` above.
                        let (job, frame) = unsafe { *self.job.get() };
                        if job == Job::Stop {
                            break;
                        }
                        work(job, part, &frame);
                        guard.counted = seen;
                        self.finished.0.fetch_add(1, Ordering::AcqRel);
                    }));
                    match ran {
                        Ok(()) => guard.done = true,
                        Err(payload) => {
                            let text = panic_text(&*payload);
                            if text != FAILED {
                                self.first_failure().get_or_insert(text);
                            }
                        }
                    }
                });
            }
            let mut guard = Guard {
                team: self,
                done: false,
                worker: false,
                counted: 0,
            };
            let result = lead(&mut own[0]);
            guard.done = true;
            // SAFETY: all others wait: `all` has returned.
            unsafe { (*self.job.get()).0 = Job::Stop };
            self.round.0.fetch_add(1, Ordering::AcqRel);
            result
        })
    }

    /// One job on all cores; returns when every part is done.
    pub(super) fn all(
        &self,
        job: Job,
        frame: Frame,
        own: &mut Part,
        work: &(dyn Fn(Job, &mut Part, &Frame) + Sync),
        meanwhile: impl FnOnce(),
    ) {
        // SAFETY: all others wait for `round`.
        unsafe { *self.job.get() = (job, frame) };
        self.finished.0.store(0, Ordering::Relaxed);
        match job {
            Job::Solved | Job::Moved => self.moved.store(0, Ordering::Relaxed),
            Job::Exact => self.missed.store(false, Ordering::Relaxed),
            _ => {}
        }
        let mut settle = Settle(self, false);
        self.round.0.fetch_add(1, Ordering::AcqRel);
        meanwhile();
        work(job, own, &frame);
        // Every other core is back, finished or failed: only then may the frame go.
        self.settle();
        settle.1 = true;
        assert!(!self.failed.load(Ordering::Acquire), "{FAILED}");
    }

    /// The part of `job` that `p` does.
    pub(super) fn work(
        &self,
        job: Job,
        p: &mut Part,
        f: &Frame,
        at: &Places,
        exact: &(dyn Fn(std::ops::Range<usize>, &Frame) -> bool + Sync),
    ) {
        let run = |q: &Option<Program>| {
            if let Some(q) = q {
                // SAFETY: the leader passes a memory of the length the programs were made for.
                // Every program writes each slot once (`lu`), so the read-after-write links of
                // `split` suffice: every slot has one writer, and no part reads what another
                // one writes in the same phase.
                unsafe { q.run_at(f.memory, f.length) };
            }
        };
        match job {
            Job::Stop => {}
            Job::First(k) => run(&p.first[k]),
            Job::Last(k) => run(&p.last[k]),
            Job::Devices => {
                p.linearise(f, at);
                self.meet();
                run(&p.first[ITER]);
            }
            Job::Solved | Job::Moved => {
                if job == Job::Solved {
                    run(&p.last[ITER]);
                    self.meet();
                }
                debug_assert!(at.x >= 1 && at.x + at.n <= f.length);
                // SAFETY: nobody writes the solution after the meeting; in the memory (above).
                let x = unsafe { std::slice::from_raw_parts(f.memory.add(at.x - 1), at.n + 1) };
                let largest = p.devices.largest_move(x);
                self.moved.fetch_max(largest.to_bits(), Ordering::Relaxed);
            }
            Job::Exact => {
                if !exact(p.rows.clone(), f) {
                    self.missed.store(true, Ordering::Relaxed);
                }
            }
            Job::Charges => p.charge(f),
        }
    }
}

impl Part {
    /// Equations whose residuals this part checks.
    pub(super) fn rows(&self) -> std::ops::Range<usize> {
        self.rows.clone()
    }

    fn linearise(&mut self, f: &Frame, at: &Places) {
        // SAFETY: the Newton start is only read during this phase; charges likewise.
        let x = unsafe { std::slice::from_raw_parts(f.x, f.x_len) };
        let [e, m, c] = self.from;
        let (ne, nm, nc) = self.devices.counts();
        for (i, (q, iq)) in self.q0.iter_mut().zip(&mut self.iq0).enumerate() {
            // SAFETY: as above, `c + i` is the number of a charge.
            unsafe {
                *q = *f.q0.add(c + i);
                *iq = *f.iq0.add(c + i);
            }
        }
        let (g, j) = (&mut self.g, &mut self.j);
        self.devices
            .linearise(x, g, j, f.ca, f.trap, &self.q0, &self.iq0);
        let put = |from: &[f64], to: usize| {
            debug_assert!(to + from.len() <= f.length);
            // SAFETY: the ranges of different parts do not overlap (`Devices::part`) and lie in
            // the memory (above).
            unsafe {
                std::ptr::copy_nonoverlapping(from.as_ptr(), f.memory.add(to), from.len());
            }
        };
        put(&g[..ne], at.g + e);
        put(&g[ne..ne + nm], at.g + at.ne + m);
        put(&g[ne + nm..ne + 2 * nm], at.g + at.ne + at.nm + m);
        put(&g[ne + 2 * nm..][..nc], at.g + at.ne + 2 * at.nm + c);
        put(&j[..ne], at.j + e);
        put(&j[ne..ne + nm], at.j + at.ne + m);
        put(&j[ne + nm..][..nc], at.j + at.ne + at.nm + c);
    }

    fn charge(&mut self, f: &Frame) {
        // SAFETY: as in `linearise`; every charge belongs to one part.
        let x = unsafe { std::slice::from_raw_parts(f.x, f.x_len) };
        self.devices.charge(x);
        for (i, &q) in self.devices.charges.q.iter().enumerate() {
            let k = self.from[2] + i;
            // SAFETY: `k` is below the charge count, the length of `q`, `iq`, `q0` and `iq0`
            // of the frame; the charges of the parts are disjoint (`Devices::part`).
            unsafe {
                *f.q.add(k) = q;
                *f.iq.add(k) = f.ca * (q - *f.q0.add(k)) - f.trap * *f.iq0.add(k);
            }
        }
    }
}

/// Programs of every phase.
pub(super) struct Plan {
    pub parts: Vec<Part>,
    pub middle: [Option<Program>; 4],
    /// Programs where sharing saves more than two meetings cost.
    pub pays: [bool; 4],
}

/// Give results of one part neighbouring slots: cores must not write the same cache line.
/// Returns the new length of the memory.
fn renumber(splits: &mut [Split], base: usize, memory: &mut Vec<f64>) {
    let mut to = vec![u32::MAX; memory.len()];
    let mut next = memory.len().next_multiple_of(16);
    for s in splits.iter() {
        for part in s.first.iter().chain([&s.middle]).chain(&s.last) {
            for c in part {
                let d = c.dst as usize;
                if d >= base && to[d] == u32::MAX {
                    to[d] = next as u32;
                    next += 1;
                }
            }
            next = next.next_multiple_of(16) + 16;
        }
    }
    let new = |s: &mut u32| {
        if to[*s as usize] != u32::MAX {
            *s = to[*s as usize];
        }
    };
    for s in splits {
        let parts = s.first.iter_mut().chain([&mut s.middle]).chain(&mut s.last);
        for c in parts.flatten() {
            new(&mut c.dst);
            if let super::code::Finish::Times(f) = &mut c.finish {
                new(f);
            }
            for p in c.lin.iter_mut().chain(&mut c.prod) {
                new(&mut p.0);
                new(&mut p.1);
            }
        }
    }
    memory.resize(next, 0.0);
}

/// Plan for `size` cores. `base`: first slot behind the symbols. `None`: no machine code.
pub(super) fn plan(
    code: &mut [Vec<Stmt>; 4],
    memory: &mut Vec<f64>,
    base: usize,
    devices: &Devices,
    row_ends: &[usize],
    size: usize,
) -> Option<Plan> {
    let mut splits: Vec<Split> = code.iter().map(|c| split(c, size)).collect();
    // Program 0 (CONST) runs once on one core, in `build`: it needs the same slots. Its part
    // programs are built below like the others but never run (cleanup 203, A3: kept, a part
    // that fails `make` still turns the team down).
    renumber(&mut splits, base, memory);
    let length = memory.len();
    let make = |c: &Vec<Stmt>| -> Option<Option<Program>> {
        if c.is_empty() {
            return Some(None);
        }
        let p = Program::new(c, length, true)?;
        p.is_native().then_some(Some(p))
    };
    let total = row_ends.last().copied().unwrap_or(0);
    let mut parts = Vec::with_capacity(size);
    let mut row = 0;
    for k in 0..size {
        let goal = total * (k + 1) / size;
        let end = if k + 1 == size {
            row_ends.len()
        } else {
            row_ends.partition_point(|&e| e <= goal).max(row)
        };
        let (devices, from) = devices.part(k, size);
        let (ne, nm, nc) = devices.counts();
        let mut part = Part {
            first: [None, None, None, None],
            last: [None, None, None, None],
            g: vec![0.0; ne + 2 * nm + nc],
            j: vec![0.0; ne + nm + nc],
            q0: vec![0.0; nc],
            iq0: vec![0.0; nc],
            devices,
            from,
            rows: row..end,
        };
        row = end;
        for (level, s) in splits.iter().enumerate() {
            part.first[level] = make(&s.first[k])?;
            part.last[level] = make(&s.last[k])?;
        }
        parts.push(part);
    }
    let pays = std::array::from_fn(|k| {
        code[k].iter().map(cost).sum::<usize>() > span(&splits[k]) + SHARING_COST
    });
    let mut middle = [None, None, None, None];
    for (m, s) in middle.iter_mut().zip(&splits) {
        *m = make(&s.middle)?;
    }
    for (c, s) in code.iter_mut().zip(splits) {
        let Split {
            first,
            middle,
            last,
        } = s;
        *c = first
            .into_iter()
            .flatten()
            .chain(middle)
            .chain(last.into_iter().flatten())
            .collect();
    }
    Some(Plan {
        parts,
        middle,
        pays,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part() -> Part {
        Part {
            first: [None, None, None, None],
            last: [None, None, None, None],
            devices: Devices::default(),
            from: [0; 3],
            g: Vec::new(),
            j: Vec::new(),
            q0: Vec::new(),
            iq0: Vec::new(),
            rows: 0..0,
        }
    }

    /// LoHuWiKa#008 C12: a worker panics on purpose; the run ends with `Error::Solver`, does
    /// not hang, and the process lives on.
    #[test]
    fn a_failed_worker_gives_a_solver_error() {
        let team = Team::new(3);
        let mut parts = vec![part(), part(), part()];
        let started = std::time::Instant::now();
        let work = |job: Job, p: &mut Part, _: &Frame| {
            assert!(
                job != Job::Exact || p.from[0] == 0,
                "worker failed on purpose"
            );
        };
        parts[2].from[0] = 1;
        let ran = team.run_guarded(&mut parts, &work, |own| {
            for _ in 0..3 {
                let frame = Frame::EMPTY;
                team.all(Job::Exact, frame, own, &work, || {});
            }
        });
        assert_eq!(
            ran.err(),
            Some(Error::Solver(
                "a core of the solver failed: worker failed on purpose".to_owned()
            ))
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    /// Review P1 of LoHuWiKa#008: the leader gives up the memory of a job only after every
    /// other core is back. One worker panics at once, another writes into the leader's memory
    /// after 50 ms; when the memory is dropped, no core may still be busy in it.
    #[test]
    fn the_leader_keeps_the_memory_until_every_core_is_back() {
        use std::sync::atomic::AtomicUsize as Busy;
        struct Memory<'a> {
            values: Vec<f64>,
            busy: &'a Busy,
            late: &'a AtomicBool,
        }
        impl Drop for Memory<'_> {
            fn drop(&mut self) {
                if self.busy.load(Ordering::Acquire) != 0 {
                    self.late.store(true, Ordering::Release);
                }
            }
        }
        let (busy, late) = (Busy::new(0), AtomicBool::new(false));
        let team = Team::new(3);
        let mut parts = vec![part(), part(), part()];
        parts[1].from[0] = 1;
        parts[2].from[0] = 2;
        let work = |_: Job, p: &mut Part, f: &Frame| match p.from[0] {
            1 => panic!("worker failed on purpose"),
            2 => {
                std::thread::sleep(std::time::Duration::from_millis(50));
                // SAFETY: the frame points at the leader's memory of 4 values.
                unsafe { *f.memory.add(2) = 1.0 };
                busy.fetch_sub(1, Ordering::AcqRel);
            }
            _ => {}
        };
        let ran = team.run_guarded(&mut parts, &work, |own| {
            let mut memory = Memory {
                values: vec![0.0; 4],
                busy: &busy,
                late: &late,
            };
            let frame = Frame {
                memory: memory.values.as_mut_ptr(),
                length: memory.values.len(),
                ..Frame::EMPTY
            };
            // Busy from the hand-over on: worker 2 may not have started when worker 1 fails.
            busy.store(1, Ordering::Release);
            team.all(Job::Charges, frame, own, &work, || {});
        });
        assert!(ran.is_err());
        assert!(
            !late.load(Ordering::Acquire),
            "memory dropped while a core worked in it"
        );
    }

    /// LoHuWiKa#204 R1, R2: a core that finished its job and then sees the failure of another
    /// core counts once, not twice. Four cores: core 1 is done at once, core 2 fails after
    /// 5 ms, core 3 still writes into the leader's memory after 300 ms. The leader may give up
    /// the memory only after core 3 is back.
    #[test]
    fn a_finished_core_counts_once_when_another_fails() {
        use std::sync::atomic::AtomicUsize as Busy;
        struct Memory<'a> {
            values: Vec<f64>,
            busy: &'a Busy,
            late: &'a AtomicBool,
        }
        impl Drop for Memory<'_> {
            fn drop(&mut self) {
                if self.busy.load(Ordering::Acquire) != 0 {
                    self.late.store(true, Ordering::Release);
                }
            }
        }
        let (busy, late) = (Busy::new(0), AtomicBool::new(false));
        let team = Team::new(4);
        let mut parts = vec![part(), part(), part(), part()];
        for (k, p) in parts.iter_mut().enumerate() {
            p.from[0] = k;
        }
        let work = |_: Job, p: &mut Part, f: &Frame| match p.from[0] {
            2 => {
                std::thread::sleep(std::time::Duration::from_millis(5));
                panic!("core 2 failed on purpose");
            }
            3 => {
                std::thread::sleep(std::time::Duration::from_millis(300));
                // SAFETY: the frame points at the leader's memory of 4 values.
                unsafe { *f.memory.add(2) = 1.0 };
                busy.fetch_sub(1, Ordering::AcqRel);
            }
            _ => {}
        };
        let ran = team.run_guarded(&mut parts, &work, |own| {
            let mut memory = Memory {
                values: vec![0.0; 4],
                busy: &busy,
                late: &late,
            };
            let frame = Frame {
                memory: memory.values.as_mut_ptr(),
                length: memory.values.len(),
                ..Frame::EMPTY
            };
            busy.store(1, Ordering::Release);
            team.all(Job::Charges, frame, own, &work, || {});
        });
        assert!(ran.is_err());
        assert!(
            !late.load(Ordering::Acquire),
            "memory dropped while a core worked in it"
        );
    }

    /// LoHuWiKa#204 R3: a panic of the leader gives its own text.
    #[test]
    fn a_failed_leader_gives_its_own_text() {
        let team = Team::new(3);
        let mut parts = vec![part(), part(), part()];
        let work = |_: Job, _: &mut Part, _: &Frame| {};
        let ran: Result<(), Error> = team.run_guarded(&mut parts, &work, |own| {
            team.all(Job::Exact, Frame::EMPTY, own, &work, || {});
            panic!("leader failed on purpose: {}", 7);
        });
        assert_eq!(
            ran.err(),
            Some(Error::Solver(
                "a core of the solver failed: leader failed on purpose: 7".to_owned()
            ))
        );
    }

    /// LoHuWiKa#204 edge case: a payload that is no text.
    #[test]
    fn a_panic_without_text_is_named_unknown() {
        assert_eq!(panic_text(&"boom"), "boom");
        assert_eq!(panic_text(&"boom".to_owned()), "boom");
        assert_eq!(panic_text(&42_u8), "unknown panic");
    }

    /// Without a failure the same team runs through.
    #[test]
    fn a_team_without_failure_runs_through() {
        let team = Team::new(3);
        let mut parts = vec![part(), part(), part()];
        let work = |_: Job, _: &mut Part, _: &Frame| {};
        let ran = team.run_guarded(&mut parts, &work, |_| 7);
        assert_eq!(ran, Ok(7));
    }
}
