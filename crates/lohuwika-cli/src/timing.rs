// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Phase times and peak memory of `lohuwika run --timing`, one JSON line on standard error.
//!
//! `compute_s` runs from "netlist text in memory" to "last value handed to the writer":
//! `parse_s + plan_s + solve_s`. File reading (`read_s`) and CSV output (`output_s`) are
//! separate.

#![allow(unsafe_code)] // one system call, see `peak_rss_bytes`

use std::io::Write;
use std::time::Duration;

/// Phase times of one run.
#[derive(Debug, Clone, Default)]
pub(crate) struct Timing {
    /// Netlist and include files: disk to memory.
    pub read: Duration,
    /// Lexer, flattening and import into a circuit.
    pub parse: Duration,
    /// Turning the netlist into machine code.
    pub plan: Duration,
    /// Operating point and time loop.
    pub solve: Duration,
    /// Formatting and writing.
    pub output: Duration,
    /// Backend of the run and why it is not the compiled one.
    pub solver: String,
    pub fallback: Option<&'static str>,
    /// Why a formula ran in the interpreter of the compiled solver (LoHuWiKa#192).
    pub interpreted: Option<&'static str>,
    /// Counters of the run.
    pub unknowns: usize,
    pub samples: usize,
    pub accepted: u32,
    pub rejected: u32,
    pub newton_iterations: u32,
    /// CPU cores of the run (LoHuWiKa#008).
    pub threads: usize,
    /// RAM budget of the results asked for (LoHuWiKa#194); `None`: auto.
    pub max_ram: Option<u64>,
    /// Bytes of packed rows in the temporary file.
    pub spilled: u64,
}

impl Timing {
    /// Backend and counters of the run `r`.
    pub(crate) fn counters(&mut self, r: &lohuwika_core::sim::circuit::SimResult) {
        self.solver.clone_from(&r.backend);
        self.unknowns = r.nodes.len() - 1;
        self.accepted = r.accepted;
        self.rejected = r.rejected;
        self.newton_iterations = r.newton_iterations;
        self.threads = r.threads;
        self.interpreted = r.interpreted;
    }

    /// Add the times and counters of `other`: the sum of many runs (LoHuWiKa#199).
    pub(crate) fn add(&mut self, other: &Self) {
        self.read += other.read;
        self.parse += other.parse;
        self.plan += other.plan;
        self.solve += other.solve;
        self.output += other.output;
        self.samples += other.samples;
        self.accepted += other.accepted;
        self.rejected += other.rejected;
        self.newton_iterations += other.newton_iterations;
        self.threads = self.threads.max(other.threads);
        self.unknowns = self.unknowns.max(other.unknowns);
        self.spilled += other.spilled;
        if self.solver.is_empty() {
            self.solver.clone_from(&other.solver);
        }
        self.fallback = self.fallback.or(other.fallback);
        self.interpreted = self.interpreted.or(other.interpreted);
    }

    /// The JSON line on `err`.
    pub(crate) fn write(&self, total: Duration, err: &mut dyn Write) {
        self.write_as(None, total, err);
    }

    /// [`Timing::write`] with the key `run` (number of a run) or `runs` (their count, for the
    /// sum) in front.
    pub(crate) fn write_as(
        &self,
        run: Option<(&str, usize)>,
        total: Duration,
        err: &mut dyn Write,
    ) {
        let compute = self.parse + self.plan + self.solve;
        let mut json = serde_json::json!({
            "timing": 1,
            "read_s": self.read.as_secs_f64(),
            "parse_s": self.parse.as_secs_f64(),
            "plan_s": self.plan.as_secs_f64(),
            "solve_s": self.solve.as_secs_f64(),
            "output_s": self.output.as_secs_f64(),
            "compute_s": compute.as_secs_f64(),
            "total_s": total.as_secs_f64(),
            "peak_rss_bytes": peak_rss_bytes(),
            "solver": self.solver,
            "fallback": self.fallback,
            "interpreted": self.interpreted,
            "unknowns": self.unknowns,
            "samples": self.samples,
            "accepted": self.accepted,
            "rejected": self.rejected,
            "newton_iterations": self.newton_iterations,
            "threads": self.threads,
            "ram_budget_bytes": lohuwika_core::sim::circuit::table::ram_budget(self.max_ram),
            "ram_budget": if self.max_ram.is_some() { "max-ram" } else { "auto" },
            "ram_free_bytes": lohuwika_core::sim::circuit::table::free_ram_room(),
            "spilled_bytes": self.spilled,
        });
        if let Some((key, n)) = run {
            json[key] = n.into();
        }
        let _ = writeln!(err, "{json}");
    }
}

/// Peak resident memory of this process; `None` where the system does not tell.
#[cfg(target_os = "linux")]
fn peak_rss_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

/// Peak working set of this process; `None` if the call fails.
#[cfg(windows)]
fn peak_rss_bytes() -> Option<u64> {
    /// `PROCESS_MEMORY_COUNTERS` of the Windows API.
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            counters: *mut Counters,
            cb: u32,
        ) -> i32;
    }
    let cb = u32::try_from(std::mem::size_of::<Counters>()).ok()?;
    let mut counters = Counters {
        cb,
        ..Counters::default()
    };
    // SAFETY: `counters` is a valid, writable PROCESS_MEMORY_COUNTERS of `cb` bytes, and the
    // pseudo handle of the current process needs no closing.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, cb) };
    (ok != 0).then_some(counters.peak_working_set_size as u64)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn peak_rss_bytes() -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sum_adds_times_and_counts_and_keeps_the_largest_sizes() {
        let one = |solver: &str, threads, fallback| Timing {
            solve: Duration::from_millis(2),
            samples: 10,
            accepted: 3,
            rejected: 1,
            newton_iterations: 7,
            threads,
            unknowns: 4,
            spilled: 5,
            solver: solver.to_owned(),
            fallback,
            ..Timing::default()
        };
        let mut sum = Timing::default();
        sum.add(&one("plan", 4, None));
        sum.add(&one("dense-LU", 2, Some("why")));
        assert_eq!(sum.solve, Duration::from_millis(4));
        assert_eq!(
            (
                sum.samples,
                sum.accepted,
                sum.rejected,
                sum.newton_iterations
            ),
            (20, 6, 2, 14)
        );
        assert_eq!((sum.threads, sum.unknowns, sum.spilled), (4, 4, 10));
        // The first solver and the first reason stay.
        assert_eq!((sum.solver.as_str(), sum.fallback), ("plan", Some("why")));
    }

    #[test]
    fn only_a_numbered_line_has_the_key_of_the_run() {
        let t = Timing {
            parse: Duration::from_secs(1),
            solve: Duration::from_secs(2),
            output: Duration::from_secs(4),
            ..Timing::default()
        };
        let line = |run| {
            let mut err = Vec::new();
            t.write_as(run, Duration::from_secs(8), &mut err);
            serde_json::from_slice::<serde_json::Value>(&err).expect("JSON")
        };
        let plain = line(None);
        // parse + plan + solve, without reading and writing.
        assert_eq!(plain["compute_s"], 3.0);
        assert_eq!(plain["ram_budget"], "auto");
        assert_eq!((plain.get("run"), plain.get("runs")), (None, None));
        assert_eq!(line(Some(("runs", 3)))["runs"], 3);
    }
}
