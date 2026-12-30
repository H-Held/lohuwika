// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Straight-line arithmetic over one `f64` memory, as x86-64 machine code or as a table.
//!
//! Every [`Stmt`] has one defined order of IEEE 754 operations (no FMA), so the machine code
//! and the table give the same bits. No compiler is needed at run time: the instructions are
//! encoded here.

#![allow(unsafe_code)] // executable memory and the call into it

pub(super) mod whole;

/// Index into the memory of a program.
pub(super) type Slot = u32;

/// What happens to the sum of a statement before it is stored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Finish {
    Plain,
    /// Times this slot.
    Times(Slot),
    /// Reciprocal.
    Recip,
}

/// `dst = finish(sum of coef * m[slot] - sum of m[a] * m[b])`, added left to right.
#[derive(Debug, Clone)]
pub(super) struct Stmt {
    pub dst: Slot,
    pub finish: Finish,
    /// Coefficient (a slot that holds it) and slot; coefficient slot 0 is the number 1.
    pub lin: Vec<(Slot, Slot)>,
    pub prod: Vec<(Slot, Slot)>,
}

/// Statements in flat arrays.
#[derive(Debug, Default)]
pub(super) struct Table {
    /// `dst`, kind (0 plain, 1 times, 2 reciprocal), factor, ends of both lists.
    head: Vec<[u32; 5]>,
    lin: Vec<(Slot, Slot)>,
    prod: Vec<(Slot, Slot)>,
    /// Memory size every index was checked against.
    size: usize,
}

impl Table {
    /// # Panics
    /// Never for statements of this module's planner: indices are checked here once.
    fn new(code: &[Stmt], size: usize) -> Option<Self> {
        let mut t = Self {
            size,
            ..Self::default()
        };
        let ok = |s: Slot| (s as usize) < size;
        for s in code {
            let (kind, by) = match s.finish {
                Finish::Plain => (0, 0),
                Finish::Times(f) => (1, f),
                Finish::Recip => (2, 0),
            };
            let pairs = s.lin.iter().chain(&s.prod);
            if !(ok(s.dst) && ok(by) && pairs.clone().all(|p| ok(p.0) && ok(p.1))) {
                return None;
            }
            t.lin.extend(&s.lin);
            t.prod.extend(&s.prod);
            t.head
                .push([s.dst, kind, by, t.lin.len() as u32, t.prod.len() as u32]);
        }
        Some(t)
    }

    fn run(&self, m: &mut [f64]) {
        let m = &mut m[..self.size];
        let (mut i, mut k) = (0, 0);
        for &[dst, kind, by, lin, prod] in &self.head {
            let (lin, prod) = (lin as usize, prod as usize);
            let mut v = 0.0;
            for (n, &(c, s)) in self.lin[i..lin].iter().enumerate() {
                let x = m[s as usize];
                let x = if c == 0 { x } else { x * m[c as usize] };
                v = if n == 0 { x } else { v + x };
            }
            for &(a, b) in &self.prod[k..prod] {
                v -= m[a as usize] * m[b as usize];
            }
            (i, k) = (lin, prod);
            m[dst as usize] = match kind {
                0 => v,
                1 => v * m[by as usize],
                _ => 1.0 / v,
            };
        }
    }
}

/// One program: machine code if this system allows it, else the table.
pub(super) enum Program {
    Table(Table),
    #[cfg(all(
        target_arch = "x86_64",
        target_pointer_width = "64",
        any(
            windows,
            target_os = "linux",
            target_os = "macos",
            target_os = "freebsd"
        )
    ))]
    Native(x64::Native),
}

impl Program {
    /// `None` if a statement addresses memory beyond `size`.
    pub(super) fn new(code: &[Stmt], size: usize, native: bool) -> Option<Self> {
        let table = Table::new(code, size)?;
        #[cfg(all(
            target_arch = "x86_64",
            target_pointer_width = "64",
            any(
                windows,
                target_os = "linux",
                target_os = "macos",
                target_os = "freebsd"
            )
        ))]
        if native {
            // SAFETY: `Table::new` above checked every index of `code` against `size`.
            if let Some(n) = unsafe { x64::Native::new(code, size) } {
                return Some(Self::Native(n));
            }
        }
        let _ = native;
        Some(Self::Table(table))
    }

    pub(super) fn is_native(&self) -> bool {
        !matches!(self, Self::Table(_))
    }

    /// Run on the memory at `m` while other programs run on it.
    ///
    /// # Safety
    /// `m` points to `length` values; nobody else writes what this program reads or writes.
    pub(super) unsafe fn run_at(&self, m: *mut f64, length: usize) {
        match self {
            // Only machine code is shared among cores: a slice would claim the whole memory.
            Self::Table(_) => unreachable!("tables run on one core"),
            #[cfg(all(target_arch = "x86_64", any(windows, unix)))]
            Self::Native(n) => unsafe { n.run_at(m, length) },
        }
    }

    /// Run on `m`, which is at least as long as the size given to [`new`](Self::new).
    pub(super) fn run(&self, m: &mut [f64]) {
        match self {
            Self::Table(t) => t.run(m),
            #[cfg(all(
                target_arch = "x86_64",
                target_pointer_width = "64",
                any(
                    windows,
                    target_os = "linux",
                    target_os = "macos",
                    target_os = "freebsd"
                )
            ))]
            Self::Native(n) => n.run(m),
        }
    }
}

#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    any(
        windows,
        target_os = "linux",
        target_os = "macos",
        target_os = "freebsd"
    )
))]
pub(super) mod x64 {
    use super::{Finish, Slot, Stmt};

    /// Register that holds the first argument (memory base): `rcx` on Windows, `rdi` else.
    const BASE: u8 = if cfg!(windows) { 1 } else { 7 };
    const LOAD: u8 = 0x10;
    const STORE: u8 = 0x11;
    const ADD: u8 = 0x58;
    const MUL: u8 = 0x59;
    const SUB: u8 = 0x5c;
    const DIV: u8 = 0x5e;

    /// Scalar SSE2 instruction `op` between `xmm<reg>` and `[base + 8 * slot]`.
    fn mem(out: &mut Vec<u8>, op: u8, reg: u8, slot: Slot) {
        out.extend([0xf2, 0x0f, op]);
        let at = slot * 8;
        if at < 128 {
            out.extend([0x40 | reg << 3 | BASE, at as u8]);
        } else {
            out.push(0x80 | reg << 3 | BASE);
            out.extend(at.to_le_bytes());
        }
    }

    /// The same between two registers.
    fn reg(out: &mut Vec<u8>, op: u8, to: u8, from: u8) {
        out.extend([0xf2, 0x0f, op, 0xc0 | to << 3 | from]);
    }

    /// Machine code of `code`: a leaf function that uses only `xmm0` and `xmm1` (volatile in
    /// both calling conventions), no stack and no branch.
    pub(super) fn encode(code: &[Stmt]) -> Vec<u8> {
        let mut o = Vec::with_capacity(code.len() * 64);
        for s in code {
            if s.lin.is_empty() {
                o.extend([0x66, 0x0f, 0x57, 0xc0]); // xorpd xmm0, xmm0
            }
            for (n, &(c, x)) in s.lin.iter().enumerate() {
                match (n, c) {
                    (0, _) => {
                        mem(&mut o, LOAD, 0, x);
                        if c != 0 {
                            mem(&mut o, MUL, 0, c);
                        }
                    }
                    (_, 0) => mem(&mut o, ADD, 0, x),
                    _ => {
                        mem(&mut o, LOAD, 1, x);
                        mem(&mut o, MUL, 1, c);
                        reg(&mut o, ADD, 0, 1);
                    }
                }
            }
            for &(a, b) in &s.prod {
                mem(&mut o, LOAD, 1, a);
                mem(&mut o, MUL, 1, b);
                reg(&mut o, SUB, 0, 1);
            }
            match s.finish {
                Finish::Plain => mem(&mut o, STORE, 0, s.dst),
                Finish::Times(f) => {
                    mem(&mut o, MUL, 0, f);
                    mem(&mut o, STORE, 0, s.dst);
                }
                Finish::Recip => {
                    mem(&mut o, LOAD, 1, 0); // slot 0 holds 1
                    reg(&mut o, DIV, 1, 0);
                    mem(&mut o, STORE, 1, s.dst);
                }
            }
        }
        o.push(0xc3); // ret
        o
    }

    /// Pages with machine code: written first, then read and execute only.
    pub(in super::super) struct Native {
        at: *mut u8,
        len: usize,
        /// Memory size the code needs.
        size: usize,
    }

    impl Native {
        /// `None` if the system refuses executable memory or `size` is too large.
        ///
        /// # Safety
        /// Every index of `code` (`dst`, factor, `lin`, `prod`) is below `size`, as
        /// `Table::new` checks: [`run`](Self::run) relies on it.
        pub(super) unsafe fn new(code: &[Stmt], size: usize) -> Option<Self> {
            // Displacements are signed 32 bit.
            if size > (i32::MAX as usize) / 8 {
                return None;
            }
            Self::of(&encode(code), size)
        }

        /// Pages with these instructions.
        pub(super) fn of(bytes: &[u8], size: usize) -> Option<Self> {
            let len = bytes.len();
            let at = os::alloc(len)?;
            // SAFETY: `at` points to at least `len` writable bytes that nothing else uses;
            // the pages are not executable yet.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at, len) };
            let pages = Self { at, len, size };
            os::protect(at, len).then_some(pages)
        }

        pub(super) fn run(&self, m: &mut [f64]) {
            // SAFETY: the slice is borrowed for this call only.
            unsafe { self.run_at(m.as_mut_ptr(), m.len()) }
        }

        /// Call the pages as a function with another argument than the memory.
        ///
        /// # Safety
        /// The pages hold a complete function of this signature that only touches what `arg`
        /// allows.
        pub(super) unsafe fn call(&self, arg: *mut core::ffi::c_void) -> u32 {
            // SAFETY: as above; the pages are executable.
            unsafe {
                let f: extern "C" fn(*mut core::ffi::c_void) -> u32 = std::mem::transmute(self.at);
                f(arg)
            }
        }

        /// # Safety
        /// As [`super::Program::run_at`].
        pub(super) unsafe fn run_at(&self, m: *mut f64, length: usize) {
            assert!(length >= self.size, "program memory too short");
            // SAFETY: the pages hold a complete function of this signature from `encode` and
            // are executable. It only touches `m[..size]`: the caller of `new` guaranteed
            // every index below `size` (checked by `Table::new` in `Program::new`).
            unsafe {
                let f: extern "C" fn(*mut f64) = std::mem::transmute(self.at);
                f(m);
            }
        }
    }

    // SAFETY: the pages are never written after `new`; `run_at` has the memory it changes from
    // its caller. `Drop` frees them once, by the last owner.
    unsafe impl Send for Native {}
    // SAFETY: as above.
    unsafe impl Sync for Native {}

    impl Drop for Native {
        fn drop(&mut self) {
            os::free(self.at, self.len);
        }
    }

    #[cfg(windows)]
    mod os {
        use core::ffi::c_void;
        #[link(name = "kernel32")]
        extern "system" {
            fn VirtualAlloc(at: *mut c_void, len: usize, kind: u32, protect: u32) -> *mut c_void;
            fn VirtualProtect(at: *mut c_void, len: usize, protect: u32, old: *mut u32) -> i32;
            fn VirtualFree(at: *mut c_void, len: usize, kind: u32) -> i32;
        }
        const COMMIT_RESERVE: u32 = 0x3000;
        const READ_WRITE: u32 = 4;
        const EXECUTE_READ: u32 = 0x20;
        const RELEASE: u32 = 0x8000;

        pub(super) fn alloc(len: usize) -> Option<*mut u8> {
            // SAFETY: asks for new pages; null on failure.
            let at =
                unsafe { VirtualAlloc(core::ptr::null_mut(), len, COMMIT_RESERVE, READ_WRITE) };
            (!at.is_null()).then_some(at.cast())
        }
        pub(super) fn protect(at: *mut u8, len: usize) -> bool {
            let mut old = 0;
            // SAFETY: the pages come from `alloc` with this length.
            unsafe { VirtualProtect(at.cast(), len, EXECUTE_READ, &mut old) != 0 }
        }
        pub(super) fn free(at: *mut u8, _len: usize) {
            // SAFETY: the pages come from `alloc` and are not used afterwards.
            unsafe { VirtualFree(at.cast(), 0, RELEASE) };
        }
    }

    #[cfg(unix)]
    mod os {
        use core::ffi::{c_int, c_long, c_void};
        extern "C" {
            fn mmap(
                at: *mut c_void,
                len: usize,
                prot: c_int,
                flags: c_int,
                fd: c_int,
                offset: c_long,
            ) -> *mut c_void;
            fn mprotect(at: *mut c_void, len: usize, prot: c_int) -> c_int;
            fn munmap(at: *mut c_void, len: usize) -> c_int;
        }
        const READ_WRITE: c_int = 3;
        const READ_EXECUTE: c_int = 5;
        /// `MAP_PRIVATE | MAP_ANONYMOUS`.
        const PRIVATE: c_int = if cfg!(target_os = "linux") {
            0x22
        } else {
            0x1002
        };

        pub(super) fn alloc(len: usize) -> Option<*mut u8> {
            // SAFETY: asks for new anonymous pages; -1 on failure.
            let at = unsafe { mmap(core::ptr::null_mut(), len, READ_WRITE, PRIVATE, -1, 0) };
            (at as isize != -1).then_some(at.cast())
        }
        pub(super) fn protect(at: *mut u8, len: usize) -> bool {
            // SAFETY: the pages come from `alloc` with this length.
            unsafe { mprotect(at.cast(), len, READ_EXECUTE) == 0 }
        }
        pub(super) fn free(at: *mut u8, len: usize) {
            // SAFETY: the pages come from `alloc` and are not used afterwards.
            unsafe { munmap(at.cast(), len) };
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn random_code(n: usize, size: u32) -> Vec<Stmt> {
        let mut r = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move |k: u32| {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            (r >> 33) as u32 % k
        };
        (0..n)
            .map(|_| Stmt {
                dst: 1 + next(size - 1),
                finish: match next(3) {
                    0 => Finish::Plain,
                    1 => Finish::Times(next(size)),
                    _ => Finish::Recip,
                },
                lin: (0..next(4)).map(|_| (next(size), next(size))).collect(),
                prod: (0..next(5)).map(|_| (next(size), next(size))).collect(),
            })
            .collect()
    }

    #[test]
    fn machine_code_and_table_give_the_same_bits() {
        for size in [8_u32, 40, 700] {
            let code = random_code(400, size);
            let start: Vec<f64> = (0..size).map(|i| 1.0 + f64::from(i) * 0.37).collect();
            let run = |native: bool| {
                let p = Program::new(&code, size as usize, native).unwrap();
                // Native code only if asked for; a system may refuse executable memory (R7).
                assert!(native || !p.is_native());
                let mut m = start.clone();
                p.run(&mut m);
                // The sign and payload of a NaN are not defined by IEEE 754.
                m.iter()
                    .map(|v| if v.is_nan() { 1 } else { v.to_bits() })
                    .collect::<Vec<_>>()
            };
            assert_eq!(run(true), run(false));
        }
    }

    #[test]
    fn index_beyond_the_memory_is_refused() {
        let s = |dst, a| Stmt {
            dst,
            finish: Finish::Plain,
            lin: vec![],
            prod: vec![(a, 0)],
        };
        assert!(Program::new(&[s(3, 2)], 4, true).is_some());
        assert!(Program::new(&[s(4, 2)], 4, true).is_none());
        assert!(Program::new(&[s(3, 4)], 4, true).is_none());
    }

    #[test]
    #[should_panic(expected = "program memory too short")]
    #[cfg(all(
        target_arch = "x86_64",
        target_pointer_width = "64",
        any(
            windows,
            target_os = "linux",
            target_os = "macos",
            target_os = "freebsd"
        )
    ))]
    fn short_memory_is_refused() {
        let code = [Stmt {
            dst: 3,
            finish: Finish::Plain,
            lin: vec![(0, 0)],
            prod: vec![],
        }];
        Program::new(&code, 4, true).unwrap().run(&mut [1.0; 3]);
    }
}
