// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#194 R2, C3 of eval.md: the budget `auto` sees the memory limit of the job object of
//! the process (Windows). Own test binary: it puts its whole process into a job with a limit.

#![cfg(windows)]
#![allow(unsafe_code)] // Windows job objects, only in this test

use core::ffi::c_void;
use lohuwika_core::sim::circuit::table::{free_ram_room, ram_budget, results_in_ram};

/// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`.
#[repr(C)]
#[derive(Default)]
struct JobLimits {
    process_time: i64,
    job_time: i64,
    flags: u32,
    min_working_set: usize,
    max_working_set: usize,
    process_count: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
    io: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> *mut c_void;
    fn SetInformationJobObject(job: *mut c_void, class: i32, info: *mut c_void, length: u32)
        -> i32;
    fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
}

const EXTENDED_LIMITS: i32 = 9;
const LIMIT_JOB_MEMORY: u32 = 0x200;
const LIMIT: u64 = 2 << 30;

#[test]
fn auto_budget_is_at_most_sixty_percent_of_a_job_limit() {
    let free_before = free_ram_room().expect("free RAM known");
    // SAFETY: null attributes and name give an unnamed job with default security; the handle
    // stays open until the process ends, so the job and its limit live as long as the test.
    let job = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
    assert!(!job.is_null(), "CreateJobObjectW failed");
    let mut limits = JobLimits {
        flags: LIMIT_JOB_MEMORY,
        job_memory: usize::try_from(LIMIT).expect("64-bit"),
        ..JobLimits::default()
    };
    let length = u32::try_from(size_of::<JobLimits>()).expect("size");
    // SAFETY: `limits` is a valid JOBOBJECT_EXTENDED_LIMIT_INFORMATION of `length` bytes and
    // `job` a job handle with all access.
    let set = unsafe {
        SetInformationJobObject(
            job,
            EXTENDED_LIMITS,
            std::ptr::addr_of_mut!(limits).cast(),
            length,
        )
    };
    assert_ne!(set, 0, "SetInformationJobObject failed");
    // SAFETY: both handles are valid; the pseudo handle of the own process needs no closing.
    let assigned = unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) };
    assert_ne!(assigned, 0, "AssignProcessToJobObject failed");
    let free = free_ram_room().expect("free RAM known");
    assert!(
        free <= LIMIT,
        "free room {free} above the job limit {LIMIT}"
    );
    assert!(free > 0, "the test process uses far less than {LIMIT}");
    let budget = ram_budget(None).expect("budget known");
    let in_ram = results_in_ram();
    assert_eq!(in_ram, 0, "no table in this process");
    assert!(
        budget <= LIMIT * 6 / 10,
        "budget {budget} above 60 % of {LIMIT}"
    );
    assert!(budget > 0);
    // Negative check: the job really lowered the room (only visible when the machine had
    // more free RAM than the limit).
    if free_before > LIMIT {
        assert!(
            free < free_before,
            "the job limit did not lower the free room"
        );
    }
}
