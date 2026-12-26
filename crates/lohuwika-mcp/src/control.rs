// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Local control channel for the human owner (LoHuWiKa#021 R10): TCP on `127.0.0.1`, one
//! JSON line per request and per answer. Only the owner token is accepted; anything else
//! gets `wrong token`. Later tickets add commands (`confirm`, LoHuWiKa#022; `watch`,
//! LoHuWiKa#026).
//!
//! Request: `{"token": "<owner token>", "command": "<name>", "args": {...}}`.
//! Answer: `{"ok": true, "result": {...}}` or `{"ok": false, "error": "<text>"}`.

use crate::token::Secret;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

/// Longest request line.
pub const MAX_LINE: u64 = 64 * 1024;
/// Time limit for reading a request.
pub const READ_TIMEOUT: Duration = Duration::from_secs(10);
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
    let _ = s.set_read_timeout(Some(READ_TIMEOUT));
    let Ok(w) = s.try_clone() else { return };
    let mut line = String::new();
    let mut r = BufReader::new(s).take(MAX_LINE);
    let a = match r.read_line(&mut line) {
        Ok(_) if line.ends_with('\n') => answer(owner, commands, line.trim_end()),
        _ => json!({"ok": false, "error": WRONG_TOKEN}),
    };
    let mut w = w;
    let _ = writeln!(w, "{a}");
    let _ = w.flush();
}

/// Start the channel on `127.0.0.1` with a free port. One thread per connection.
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
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let owner = Arc::clone(&owner);
            let commands = commands.clone();
            std::thread::spawn(move || serve_conn(s, &owner, &commands));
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
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .map_err(|e| format!("cannot reach control channel {addr}: {e}"))?;
    s.set_read_timeout(Some(Duration::from_secs(30)))
        .map_err(|e| e.to_string())?;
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
}
