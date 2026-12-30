// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Local control channel for the human owner (LoHuWiKa#021 R10): TCP on `127.0.0.1`, one
//! JSON line per request and per answer. Only the owner token is accepted; anything else
//! gets `wrong token`. Later tickets add commands (`confirm`, LoHuWiKa#022; `watch`,
//! LoHuWiKa#026).
//!
//! Request: `{"token": "<owner token>", "command": "<name>", "args": {...}}`.
//! Answer: `{"ok": true, "result": {...}}` or `{"ok": false, "error": "<text>"}`.

use crate::deadline::{Deadline, Slot};
use crate::token::Secret;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Longest request line.
pub const MAX_LINE: u64 = 64 * 1024;
/// Time limit for reading a whole request line (and for writing the answer).
pub const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Most connections served at the same time.
pub const MAX_CONNECTIONS: usize = 16;
/// Text for every request without the owner token.
pub const WRONG_TOKEN: &str = "wrong token";

/// A control command: gets `args`, returns the result or an error text.
pub type Command = Arc<dyn Fn(&Value) -> Result<Value, String> + Send + Sync>;

/// Commands by name.
#[derive(Clone, Default)]
pub struct Commands(BTreeMap<String, Command>);

impl Commands {
    /// Commands of LoHuWiKa#021: `ping` (answers `{"pong": true, "version": ...}`).
    #[must_use]
    pub fn base() -> Self {
        let mut c = Self::default();
        c.add(
            "ping",
            Arc::new(|_| Ok(json!({"pong": true, "version": crate::server::VERSION}))),
        );
        c
    }

    /// Add or replace a command.
    pub fn add(&mut self, name: &str, cmd: Command) {
        self.0.insert(name.to_owned(), cmd);
    }
}

/// Answer one request line.
#[must_use]
pub fn answer(owner: &Secret, commands: &Commands, line: &str) -> Value {
    let req: Value = serde_json::from_str(line).unwrap_or(Value::Null);
    let token = req.get("token").and_then(Value::as_str).unwrap_or("");
    if !owner.matches(token) {
        return json!({"ok": false, "error": WRONG_TOKEN});
    }
    let name = req.get("command").and_then(Value::as_str).unwrap_or("");
    let Some(cmd) = commands.0.get(name) else {
        return json!({"ok": false, "error": format!("unknown command '{name}'")});
    };
    match cmd(req.get("args").unwrap_or(&Value::Null)) {
        Ok(r) => json!({"ok": true, "result": r}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

fn serve_conn(s: TcpStream, owner: &Secret, commands: &Commands) {
    let (Ok(rs), Ok(ws)) = (s.try_clone(), s.try_clone()) else {
        return;
    };
    let mut line = Vec::new();
    // One limit for the whole request line, not per read.
    let mut r = BufReader::new(Deadline::new(rs, READ_TIMEOUT)).take(MAX_LINE);
    let a = match r.read_until(b'\n', &mut line) {
        Ok(_) if line.ends_with(b"\n") => match std::str::from_utf8(&line) {
            Ok(text) => answer(owner, commands, text.trim_end()),
            Err(_) => json!({"ok": false, "error": WRONG_TOKEN}),
        },
        _ => json!({"ok": false, "error": WRONG_TOKEN}),
    };
    let mut w = Deadline::new(ws, READ_TIMEOUT);
    let _ = writeln!(w, "{a}");
    let _ = w.flush();
}

/// Start the channel on `127.0.0.1` with a free port. One thread per connection, at most
/// [`MAX_CONNECTIONS`]; more are closed at once.
///
/// # Errors
/// `cannot open control channel: <reason>`.
pub fn start(owner: Secret, commands: Commands) -> Result<SocketAddr, String> {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|e| format!("cannot open control channel: {e}"))?;
    let addr = l
        .local_addr()
        .map_err(|e| format!("cannot open control channel: {e}"))?;
    let owner = Arc::new(owner);
    let active = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(s) = s else {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            };
            if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                active.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let (owner, commands, active) =
                (Arc::clone(&owner), commands.clone(), Arc::clone(&active));
            std::thread::spawn(move || {
                let _slot = Slot(&active);
                serve_conn(s, &owner, &commands);
            });
        }
    });
    Ok(addr)
}

/// Client side: send one request, return the answer object.
///
/// # Errors
/// I/O or JSON errors as text.
pub fn request(
    addr: SocketAddr,
    token: &str,
    command: &str,
    args: &Value,
) -> Result<Value, String> {
    request_within(addr, token, command, args, Duration::from_secs(30))
}

/// Whether the server with this owner token answers at `addr` (LoHuWiKa#352).
#[must_use]
pub fn answers(addr: SocketAddr, token: &str) -> bool {
    let limit = Duration::from_secs(5);
    request_within(addr, token, "ping", &json!({}), limit).is_ok_and(|a| a["ok"] == true)
}

fn request_within(
    addr: SocketAddr,
    token: &str,
    command: &str,
    args: &Value,
    limit: Duration,
) -> Result<Value, String> {
    let mut s = TcpStream::connect_timeout(&addr, limit.min(Duration::from_secs(5)))
        .map_err(|e| format!("cannot reach control channel {addr}: {e}"))?;
    s.set_read_timeout(Some(limit)).map_err(|e| e.to_string())?;
    let req = json!({"token": token, "command": command, "args": args});
    writeln!(s, "{req}").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(s)
        .take(16 * 1024 * 1024)
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    serde_json::from_str(line.trim_end()).map_err(|e| format!("bad answer: {e}"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn only_the_owner_token_is_accepted() {
        let owner = Secret::random().unwrap();
        let other = Secret::random().unwrap();
        let c = Commands::base();
        let line = |t: &str| json!({"token": t, "command": "ping"}).to_string();
        assert_eq!(answer(&owner, &c, &line(owner.expose()))["ok"], true);
        for bad in [
            line(other.expose()),
            line(""),
            "{}".into(),
            "GET / HTTP/1.1".into(),
        ] {
            assert_eq!(
                answer(&owner, &c, &bad),
                json!({"ok": false, "error": "wrong token"}),
                "{bad}"
            );
        }
        let unknown = json!({"token": owner.expose(), "command": "nope"}).to_string();
        assert_eq!(
            answer(&owner, &c, &unknown),
            json!({"ok": false, "error": "unknown command 'nope'"})
        );
    }

    /// LoHuWiKa#356: 16 open connections; the next one is closed without an answer.
    #[test]
    fn connections_have_a_limit() {
        let owner = Secret::random().unwrap();
        let token = owner.expose().to_owned();
        let addr = start(owner, Commands::base()).unwrap();
        let connect = || {
            let s = TcpStream::connect(addr).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            s
        };
        let mut idle: Vec<_> = (0..MAX_CONNECTIONS).map(|_| connect()).collect();
        let mut buf = [0; 1];
        assert_eq!(connect().read(&mut buf).unwrap(), 0, "closed at once");
        // An accepted one still gets its answer, and a closed one makes room.
        let mut one = idle.pop().unwrap();
        writeln!(one, "{}", json!({"token": token, "command": "ping"})).unwrap();
        let mut line = String::new();
        BufReader::new(one).read_line(&mut line).unwrap();
        assert!(line.starts_with("{\"ok\":true"), "{line}");
        drop(idle);
        std::thread::sleep(Duration::from_millis(500));
        assert!(answers(addr, &token));
    }
}
