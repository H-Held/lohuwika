// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Memory of freed results goes back to the system (LoHuWiKa#305).
#![allow(unsafe_code)] // one library call, see `return_large_blocks`

/// Buffers of at least this many bytes get their own pages. Below a block of a result
/// (`BLOCK_VALUES` in `table.rs`, about 1 MiB), above a piece of CSV text.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const LARGE: core::ffi::c_int = 512 << 10;

/// From now on every large buffer goes back to the system when it is freed.
///
/// glibc does this only at first: when such a buffer is freed, glibc raises its limit, and later
/// ones come from a heap per thread. A heap keeps freed blocks, and a run on another thread cannot
/// use them. So the process held up to 28 MiB of free blocks in the measured runs. A fixed
/// limit is never raised. Other systems are not changed.
pub(crate) fn return_large_blocks() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        use core::ffi::c_int;
        /// `M_MMAP_THRESHOLD` of `malloc.h`.
        const MMAP_THRESHOLD: c_int = -3;
        extern "C" {
            fn mallopt(param: c_int, value: c_int) -> c_int;
        }
        // SAFETY: `mallopt` of glibc takes two numbers, locks the heap itself and may be called
        // at any time. A refused value changes nothing.
        let _ = unsafe { mallopt(MMAP_THRESHOLD, LARGE) };
    }
}
