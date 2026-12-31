// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Confirmation of edit calls by the owner (LoHuWiKa#022 R4). With `--confirm on` (the
//! default) an edit call waits until the owner runs `lohuwika-mcp confirm <call id>`. That
//! goes over the control channel, which needs the owner token; the AI client never gets
//! it. No confirmation within [`TIMEOUT`]: `edit not confirmed within 60 s`, nothing is
//! changed.

use crate::control::Commands;
use crate::error::McpError;
use crate::server::Log;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long an edit waits for the owner.
pub const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug)]
struct Pending {
    tool: String,
    args: Value,
    confirmed: bool,
}

#[derive(Debug, Default)]
struct State {
    next: u64,
    pending: BTreeMap<u64, Pending>,
}

/// Edit calls waiting for the owner.
#[derive(Debug)]
pub struct Confirmations {
    state: Mutex<State>,
    cv: Condvar,
    timeout: Duration,
}

impl Confirmations {
    /// New registry with the time limit [`TIMEOUT`].
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State::default()),
            cv: Condvar::new(),
            timeout: TIMEOUT,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Register a call of `tool` and wait for the owner. The server log names the call id
    /// and the tool, never the arguments (only the `pending` command shows them to the
    /// owner).
    ///
    /// # Errors
    /// `edit not confirmed within 60 s` (`edit_not_confirmed`).
    pub fn wait(&self, tool: &str, args: &Value, log: &Log) -> Result<u64, McpError> {
        let mut st = self.lock();
        st.next += 1;
        let id = st.next;
        st.pending.insert(
            id,
            Pending {
                tool: tool.to_owned(),
                args: args.clone(),
                confirmed: false,
            },
        );
        log(&format!(
            "call {id} waits for confirmation: tool {tool}; run: lohuwika-mcp confirm {id}"
        ));
        let end = Instant::now() + self.timeout;
        loop {
            if st.pending.get(&id).is_some_and(|p| p.confirmed) {
                st.pending.remove(&id);
                return Ok(id);
            }
            let now = Instant::now();
            if now >= end {
                st.pending.remove(&id);
                drop(st);
                log(&format!("call {id}: not confirmed within 60 s"));
                return Err(McpError::edit_not_confirmed(
                    "edit not confirmed within 60 s",
                ));
            }
            st = self
                .cv
                .wait_timeout(st, end - now)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }

    /// Confirm call `id`.
    ///
    /// # Errors
    /// `no pending call <id>`.
    pub fn confirm(&self, id: u64) -> Result<Value, String> {
        let mut st = self.lock();
        let p = st
            .pending
            .get_mut(&id)
            .filter(|p| !p.confirmed)
            .ok_or_else(|| format!("no pending call {id}"))?;
        p.confirmed = true;
        let tool = p.tool.clone();
        drop(st);
        self.cv.notify_all();
        Ok(json!({"call": id, "tool": tool, "confirmed": true}))
    }

    /// Waiting calls with tool and arguments.
    #[must_use]
    pub fn pending(&self) -> Value {
        let st = self.lock();
        let calls: Vec<Value> = st
            .pending
            .iter()
            .filter(|(_, p)| !p.confirmed)
            .map(|(id, p)| json!({"call": id, "tool": p.tool, "arguments": p.args}))
            .collect();
        json!({"calls": calls})
    }

    /// Add the control commands `confirm` (`args: {"call": <id>}`) and `pending`.
    pub fn add_commands(self: &Arc<Self>, c: &mut Commands) {
        let me = Arc::clone(self);
        c.add(
            "confirm",
            Arc::new(move |args| {
                let id = args
                    .get("call")
                    .and_then(Value::as_u64)
                    .ok_or("confirm needs args {\"call\": <call id>}")?;
                me.confirm(id)
            }),
        );
        let me = Arc::clone(self);
        c.add("pending", Arc::new(move |_| Ok(me.pending())));
    }
}

/// Test hook: a registry with another time limit (only for unit tests of this module).
#[cfg(test)]
fn with_timeout(t: Duration) -> Arc<Confirmations> {
    Arc::new(Confirmations {
        state: Mutex::new(State::default()),
        cv: Condvar::new(),
        timeout: t,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn quiet() -> Log {
        Arc::new(|_| {})
    }

    #[test]
    fn confirmed_call_goes_on() {
        let c = Confirmations::new();
        let c2 = Arc::clone(&c);
        let t =
            std::thread::spawn(move || c2.wait("pcb_add_via", &json!({"net": "GND"}), &quiet()));
        let mut seen = Value::Null;
        for _ in 0..200 {
            seen = c.pending();
            if !seen["calls"].as_array().unwrap().is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            seen,
            json!({"calls": [{"call": 1, "tool": "pcb_add_via", "arguments": {"net": "GND"}}]})
        );
        assert_eq!(c.confirm(1).unwrap()["confirmed"], true);
        assert_eq!(t.join().unwrap(), Ok(1));
        assert_eq!(c.pending(), json!({"calls": []}));
        assert_eq!(c.confirm(1).unwrap_err(), "no pending call 1");
    }

    #[test]
    fn unconfirmed_call_fails_after_the_limit() {
        let c = with_timeout(Duration::from_millis(50));
        let e = c.wait("pcb_add_via", &Value::Null, &quiet()).unwrap_err();
        assert_eq!(e.message, "edit not confirmed within 60 s");
        assert_eq!(e.name, "edit_not_confirmed");
        assert_eq!(c.confirm(1).unwrap_err(), "no pending call 1");
        assert_eq!(TIMEOUT, Duration::from_secs(60));
    }

    #[test]
    fn a_call_is_confirmed_once_only() {
        let c = Confirmations::new();
        c.lock().pending.insert(
            7,
            Pending {
                tool: "pcb_add_via".to_owned(),
                args: Value::Null,
                confirmed: false,
            },
        );
        assert_eq!(
            c.confirm(7),
            Ok(json!({"call": 7, "tool": "pcb_add_via", "confirmed": true}))
        );
        assert_eq!(c.confirm(7), Err("no pending call 7".to_owned()));
        assert_eq!(c.pending(), json!({"calls": []}));
    }

    #[test]
    fn the_confirm_command_needs_a_call_number() {
        let owner = crate::token::Secret::random().unwrap();
        let mut commands = Commands::base();
        Confirmations::new().add_commands(&mut commands);
        let ask = |args: Value| {
            let line = json!({"token": owner.expose(), "command": "confirm", "args": args});
            crate::control::answer(&owner, &commands, &line.to_string())
        };
        for bad in [json!({}), json!({"call": "1"}), json!({"call": -1})] {
            assert_eq!(
                ask(bad.clone()),
                json!({"ok": false, "error": "confirm needs args {\"call\": <call id>}"}),
                "{bad}"
            );
        }
        assert_eq!(
            ask(json!({"call": 3})),
            json!({"ok": false, "error": "no pending call 3"})
        );
    }
}
