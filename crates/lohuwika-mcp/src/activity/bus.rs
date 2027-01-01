// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Event bus (LoHuWiKa#026 R8): the source never waits for a client. The bus keeps the
//! last [`CLIENT_BUFFER`] entries; every client reads with its own cursor (`next`). A
//! client more than [`CLIENT_BUFFER`] entries behind loses the oldest ones and gets one
//! `dropped` event with their count first.
//!
//! ```
//! use lohuwika_mcp::activity::bus::{Bus, Entry};
//! let bus = Bus::new();
//! let start = bus.next();
//! for i in 0..1500 {
//!     bus.publish(serde_json::json!({"kind": "move", "n": i}));
//! }
//! let (entries, _next) = bus.read(start, 10);
//! let Entry::Event(first) = &entries[0] else { panic!() };
//! assert_eq!(first["kind"], "dropped");
//! assert_eq!(first["count"], 500);
//! ```

use super::event;
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Entries one client may be behind before the oldest are dropped.
pub const CLIENT_BUFFER: usize = 1000;

/// One entry of the stream.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// An event.
    Event(Value),
    /// The source ended (for example `KiCad closed; event stream ended`). Streams of
    /// `watch` stop here; `activity_read` skips it.
    End(String),
}

#[derive(Default)]
struct Inner {
    ring: VecDeque<Entry>,
    /// Number of the first entry in `ring`.
    first: u64,
}

impl Inner {
    fn next(&self) -> u64 {
        self.first + self.ring.len() as u64
    }
}

/// The bus. Shared by the source and all clients.
#[derive(Default)]
pub struct Bus {
    inner: Mutex<Inner>,
    cv: Condvar,
}

impl Bus {
    /// Empty bus; the first entry gets number 0.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn push(&self, e: Entry) {
        let mut g = self.lock();
        if g.ring.len() == CLIENT_BUFFER {
            g.ring.pop_front();
            g.first += 1;
        }
        g.ring.push_back(e);
        drop(g);
        self.cv.notify_all();
    }

    /// Add an event. Never blocks on a client.
    pub fn publish(&self, event: Value) {
        self.push(Entry::Event(event));
    }

    /// Mark the end of the source with a text.
    pub fn end(&self, text: &str) {
        self.push(Entry::End(text.to_owned()));
    }

    /// Cursor of the next entry: a client starting now reads from here.
    #[must_use]
    pub fn next(&self) -> u64 {
        self.lock().next()
    }

    /// Number of the oldest entry still kept.
    #[must_use]
    pub fn oldest(&self) -> u64 {
        self.lock().first
    }

    /// Entries from cursor `since`, at most `limit` (a `dropped` event counts as one), and
    /// the cursor for the next read. `since` after the newest entry reads nothing.
    #[must_use]
    pub fn read(&self, since: u64, limit: usize) -> (Vec<Entry>, u64) {
        let g = self.lock();
        let mut out = Vec::new();
        let mut from = since.min(g.next());
        let mut budget = limit;
        if from < g.first && budget > 0 {
            let t = lohuwika_trace::time::format_utc_ms(lohuwika_trace::time::now_ms());
            out.push(Entry::Event(event::dropped(&t, g.first - from)));
            from = g.first;
            budget -= 1;
        }
        if from < g.first {
            return (out, from);
        }
        let skip = usize::try_from(from - g.first).unwrap_or(usize::MAX);
        let before = out.len();
        out.extend(g.ring.iter().skip(skip).take(budget).cloned());
        let next = from + (out.len() - before) as u64;
        (out, next)
    }

    /// Wait until an entry at or after `since` exists or `timeout` passed. Returns whether
    /// one exists.
    #[must_use]
    pub fn wait(&self, since: u64, timeout: Duration) -> bool {
        let g = self.lock();
        let (g, _) = self
            .cv
            .wait_timeout_while(g, timeout, |i| i.next() <= since)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        g.next() > since
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    fn kinds(e: &[Entry]) -> Vec<String> {
        e.iter()
            .map(|e| match e {
                Entry::Event(v) => v["kind"].as_str().unwrap().to_owned(),
                Entry::End(t) => format!("end:{t}"),
            })
            .collect()
    }

    #[test]
    fn client_reading_in_time_loses_nothing() {
        // C15: 10 events per second, read once per second: never 1000 behind.
        let bus = Bus::new();
        let mut cursor = bus.next();
        let mut got = 0;
        for _second in 0..20 {
            for i in 0..10 {
                bus.publish(json!({"kind": "move", "i": i}));
            }
            let (e, next) = bus.read(cursor, 1000);
            assert!(!kinds(&e).contains(&"dropped".to_owned()));
            got += e.len();
            cursor = next;
        }
        assert_eq!(got, 200);
        assert_eq!(cursor, 200);
    }

    #[test]
    fn stalled_client_gets_one_dropped_event_with_the_count() {
        // C16: the client stops reading, 1500 events arrive.
        let bus = Bus::new();
        let cursor = bus.next();
        for i in 0..1500 {
            bus.publish(json!({"kind": "move", "i": i}));
        }
        let (e, next) = bus.read(cursor, 1000);
        assert_eq!(e.len(), 1000);
        let Entry::Event(d) = &e[0] else { panic!() };
        assert_eq!(d["kind"], "dropped");
        assert_eq!(d["count"], 500);
        let Entry::Event(first) = &e[1] else { panic!() };
        assert_eq!(first["i"], 500, "oldest kept event follows");
        // 999 events were returned after the dropped event: the next read gets the last.
        assert_eq!(next, 1499);
        let (rest, next) = bus.read(next, 1000);
        assert_eq!(rest.len(), 1);
        let Entry::Event(last) = &rest[0] else {
            panic!()
        };
        assert_eq!(last["i"], 1499);
        assert_eq!(next, 1500);
        // Up to date now: nothing, no second dropped event.
        assert_eq!(bus.read(next, 1000), (Vec::new(), 1500));
    }

    #[test]
    fn other_clients_are_not_affected_by_a_slow_one() {
        let bus = Bus::new();
        let slow = bus.next();
        let mut fast = bus.next();
        for i in 0..1500 {
            bus.publish(json!({"kind": "move", "i": i}));
            if i % 100 == 99 {
                let (e, n) = bus.read(fast, 1000);
                assert_eq!(e.len(), 100);
                fast = n;
            }
        }
        assert_eq!(fast, 1500);
        assert_eq!(bus.read(slow, 1).0.len(), 1);
    }

    #[test]
    fn cursor_after_the_newest_entry_reads_nothing() {
        let bus = Bus::new();
        bus.publish(json!({"kind": "add"}));
        assert_eq!(bus.read(7, 10), (Vec::new(), 1));
        assert_eq!(bus.read(0, 0), (Vec::new(), 0));
    }

    #[test]
    fn end_marker_and_wait() {
        let bus = Arc::new(Bus::new());
        assert!(!bus.wait(0, Duration::from_millis(20)));
        let b = Arc::clone(&bus);
        let t = std::thread::spawn(move || b.wait(0, Duration::from_secs(10)));
        std::thread::sleep(Duration::from_millis(50));
        bus.end("KiCad closed; event stream ended");
        assert!(t.join().unwrap());
        assert_eq!(
            kinds(&bus.read(0, 10).0),
            vec!["end:KiCad closed; event stream ended"]
        );
    }
}
