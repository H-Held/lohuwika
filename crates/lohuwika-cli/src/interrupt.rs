// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Ctrl+C for the whole CLI (LoHuWiKa#124): one handler per process sets one flag.
//!
//! `ctrlc` accepts one handler per process; a second `set_handler` is refused and the first
//! handler stays. So `report --watch`, `live` and `route` share this handler: each command calls
//! [`begin`] at its start (resets the flag) and polls or passes on the flag it returns.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Once;

/// Set by Ctrl+C (or [`crate::request_stop`]); reset by [`begin`].
static STOP: AtomicBool = AtomicBool::new(false);

/// Start of a command that reacts to Ctrl+C: install the handler once, reset the flag.
pub(crate) fn begin() -> &'static AtomicBool {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // Refused only if a caller of this library installed its own handler first; then
        // Ctrl+C reaches that handler and [`crate::request_stop`] still works.
        let _ = ctrlc::set_handler(request);
    });
    STOP.store(false, Ordering::SeqCst);
    &STOP
}

/// What Ctrl+C does: ask the running command to stop.
pub(crate) fn request() {
    STOP.store(true, Ordering::SeqCst);
}
