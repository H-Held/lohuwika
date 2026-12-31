// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Order and memory of many runs (LoHuWiKa#199): a run starts only when the RAM budget of the
//! results (LoHuWiKa#194) has room for the size its result will have.
//!
//! The size comes from the runs so far: with `--max-ram` the first run is alone and measured;
//! with `auto` it tells its expected size after a part of its time, so that the others need not
//! wait for its end. A result takes its place until it is written. With no result open, the next
//! run always starts: the work never stops.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use lohuwika_core::sim::circuit::table::ram_budget;

/// Places of the results of `n` runs.
pub(crate) struct Room {
    state: Mutex<State>,
    changed: Condvar,
    n: usize,
    /// `--max-ram`; `None`: auto.
    max_ram: Option<u64>,
}

#[derive(Debug, Default)]
struct State {
    /// Next run to start.
    next: usize,
    /// Bytes per started run: expected, then real, 0 when written.
    held: Vec<u64>,
    /// Their sum.
    total: u64,
    /// Runs started and not written.
    open: usize,
    /// Most runs open at once (tests).
    most: usize,
    /// Runs that go now; the most at once and the most bytes held at once (tests).
    running: usize,
    most_running: usize,
    peak: u64,
    /// Expected bytes of a result; `None`: not known yet.
    expected: Option<u64>,
}

impl State {
    /// Run `k` holds `bytes` now.
    fn hold(&mut self, k: usize, bytes: u64) {
        self.total = self
            .total
            .saturating_sub(self.held[k])
            .saturating_add(bytes);
        self.held[k] = bytes;
        self.peak = self.peak.max(self.total);
    }
}

impl Room {
    /// For `n` runs; `expected`: size known from runs before.
    pub(crate) fn new(n: usize, max_ram: Option<u64>, expected: Option<u64>) -> Self {
        Self {
            state: Mutex::new(State {
                expected,
                ..State::default()
            }),
            changed: Condvar::new(),
            n,
            max_ram,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next run to start; waits for room. `None`: no run left.
    pub(crate) fn take(&self) -> Option<usize> {
        let mut s = self.lock();
        loop {
            if s.next >= self.n {
                return None;
            }
            let fits = s.expected.is_some_and(|e| {
                ram_budget(self.max_ram).map_or(true, |b| s.total.saturating_add(e) <= b)
            });
            if s.open == 0 || fits {
                let k = s.next;
                s.next += 1;
                s.open += 1;
                s.most = s.most.max(s.open);
                s.running += 1;
                s.most_running = s.most_running.max(s.running);
                let expected = s.expected.unwrap_or(0);
                s.held.push(0);
                s.hold(k, expected);
                return Some(k);
            }
            s = self.changed.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Early size of the results. Not with `--max-ram`: there only a finished run counts.
    pub(crate) fn expect(&self, bytes: u64) {
        let mut s = self.lock();
        if self.max_ram.is_none() && s.expected.is_none() {
            s.expected = Some(bytes);
            self.changed.notify_all();
        }
    }

    /// Run `k` has ended and holds `bytes`; `most`: the most it can take, `None` for a
    /// run that failed.
    pub(crate) fn ended(&self, k: usize, bytes: u64, most: Option<u64>) {
        let mut s = self.lock();
        s.hold(k, bytes);
        s.running -= 1;
        s.expected = match (most, s.expected) {
            (Some(m), e) => Some(m.max(e.unwrap_or(0))),
            (None, None) if self.max_ram.is_none() => Some(0),
            (None, e) => e,
        };
        self.changed.notify_all();
    }

    /// `result` of run `k` is written: free its memory, then its place (LoHuWiKa#255).
    pub(crate) fn written<T>(&self, k: usize, result: T) {
        drop(result);
        let mut s = self.lock();
        s.hold(k, 0);
        s.open -= 1;
        self.changed.notify_all();
    }

    /// Start no further run.
    pub(crate) fn stop(&self) {
        self.lock().next = self.n;
        self.changed.notify_all();
    }

    /// Expected size of a result.
    pub(crate) fn expected(&self) -> Option<u64> {
        self.lock().expected
    }

    /// Whether one result alone is larger than `--max-ram`.
    pub(crate) fn too_small(&self) -> bool {
        self.max_ram
            .zip(self.expected())
            .is_some_and(|(m, e)| e > m)
    }

    /// Most runs that went at once and most bytes held at once.
    #[cfg(test)]
    pub(crate) fn most(&self) -> (usize, u64) {
        let s = self.lock();
        (s.most_running, s.peak)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    /// `n` runs of `size` bytes on `jobs` threads, each written after its end; the most bytes
    /// held at once and the most runs open at once.
    ///
    /// The runs after the first one, which is alone, end only when `together` were open at the
    /// same time, at the latest after 10 s. TC-396-1: before, every run ended after 2 ms, also
    /// when the system had not yet let another thread go on. Thread `k` starts `k * late` ms
    /// after the first one, as on a busy machine.
    fn work(
        (n, jobs): (usize, u64),
        size: u64,
        max_ram: Option<u64>,
        together: u64,
        late: u64,
    ) -> (u64, usize) {
        let room = Room::new(n, max_ram, None);
        let start = std::time::Instant::now();
        let (now, most) = (AtomicU64::new(0), AtomicU64::new(0));
        std::thread::scope(|s| {
            for thread in 0..jobs {
                let (room, now, most, start) = (&room, &now, &most, &start);
                s.spawn(move || {
                    std::thread::sleep(Duration::from_millis(thread * late));
                    while let Some(k) = room.take() {
                        let held = now.fetch_add(size, Ordering::SeqCst) + size;
                        most.fetch_max(held, Ordering::SeqCst);
                        // Time for one run too many.
                        std::thread::sleep(Duration::from_millis(2));
                        while k > 0
                            && most.load(Ordering::SeqCst) < together * size
                            && start.elapsed() < Duration::from_secs(10)
                        {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        room.ended(k, size, Some(size));
                        now.fetch_sub(size, Ordering::SeqCst);
                        room.written(k, ());
                    }
                });
            }
        });
        let open = room.lock().most;
        (most.into_inner(), open)
    }

    #[test]
    fn c5_budget_for_two_results_holds_two() {
        for late in [0, 20] {
            let work = |max_ram, together| work((8, 8), 100, Some(max_ram), together, late);
            assert_eq!(work(250, 2), (200, 2));
            assert_eq!(work(200, 2), (200, 2));
            assert_eq!(work(199, 1), (100, 1));
        }
    }

    #[test]
    fn c8_a_result_above_the_budget_runs_alone() {
        assert_eq!(work((4, 4), 100, Some(1), 1, 0), (100, 1));
        let room = Room::new(2, Some(1), None);
        assert!(!room.too_small());
        let k = room.take().unwrap();
        room.ended(k, 100, Some(100));
        assert!(room.too_small());
        // Unlimited or unknown: never too small.
        assert!(!Room::new(2, None, Some(u64::MAX)).too_small());
    }

    #[test]
    fn c6_enough_room_lets_every_job_start() {
        let room = Room::new(4, Some(1000), Some(100));
        let all: Vec<_> = (0..4).map(|_| room.take()).collect();
        assert_eq!(all, [Some(0), Some(1), Some(2), Some(3)]);
        assert_eq!(room.take(), None);
    }

    #[test]
    fn auto_starts_the_others_with_the_early_size() {
        let room = Room::new(2, None, None);
        assert_eq!(room.take(), Some(0));
        room.expect(1);
        assert_eq!(room.take(), Some(1));
        // With `--max-ram` the early size does not count.
        let room = Room::new(2, Some(1000), None);
        room.take();
        room.expect(1);
        assert_eq!(room.expected(), None);
    }

    #[test]
    fn a_failed_first_run_does_not_block_the_others() {
        for max_ram in [None, Some(100)] {
            let room = Room::new(2, max_ram, None);
            let k = room.take().unwrap();
            room.ended(k, 0, None);
            room.written(k, ());
            assert_eq!(room.take(), Some(1));
        }
    }

    /// LoHuWiKa#255: the next run must not start before the memory of the result is free.
    #[test]
    fn a_result_is_gone_before_its_place_is_free() {
        struct Rows<'a>(&'a Room, &'a AtomicU64);
        impl Drop for Rows<'_> {
            fn drop(&mut self) {
                self.1.store(self.0.lock().total, Ordering::SeqCst);
            }
        }
        let (room, held) = (Room::new(1, Some(100), None), AtomicU64::new(0));
        let k = room.take().unwrap();
        room.ended(k, 70, Some(70));
        room.written(k, Rows(&room, &held));
        assert_eq!((held.into_inner(), room.lock().total), (70, 0));
    }

    #[test]
    fn stop_ends_the_waiting() {
        let room = Room::new(5, Some(1), None);
        room.take();
        std::thread::scope(|s| {
            let waiting = s.spawn(|| room.take());
            room.stop();
            assert_eq!(waiting.join().unwrap(), None);
        });
    }
}
