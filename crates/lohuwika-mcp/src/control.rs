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

/// Body of a stream command: writes lines with [`StreamOut::send`] until it returns.
pub type StreamBody = Box<dyn FnOnce(&mut StreamOut) + Send>;
/// A stream command (LoHuWiKa#026 `watch`): checks `args`, returns the first answer and
/// the body that streams after it, or an error text.
pub type StreamCommand = Arc<dyn Fn(&Value) -> Result<(Value, StreamBody), String> + Send + Sync>;
/// Time limit of one write of a stream line: a client that reads nothing for this long is
/// disconnected.
pub const STREAM_WRITE_TIMEOUT: Duration = Duration::from_secs(60);

/// Writer of a stream: one JSON line per [`StreamOut::send`].
pub struct StreamOut {
    s: TcpStream,
}

impl StreamOut {
    /// Send one line; `false` when the client is gone or too slow.
    pub fn send(&mut self, v: &Value) -> bool {
        writeln!(self.s, "{v}")
            .and_then(|()| self.s.flush())
            .is_ok()
    }

    /// Whether the client closed the connection.
    #[must_use]
    pub fn peer_closed(&self) -> bool {
        if self.s.set_nonblocking(true).is_err() {
            return true;
        }
        let mut b = [0u8; 1];
        let closed = match self.s.peek(&mut b) {
            Ok(0) => true,
            Ok(_) => false,
            Err(e) => e.kind() != std::io::ErrorKind::WouldBlock,
        };
        closed || self.s.set_nonblocking(false).is_err()
    }
}

/// Commands by name.
#[derive(Clone, Default)]
pub struct Commands {
    plain: BTreeMap<String, Command>,
    streams: BTreeMap<String, StreamCommand>,
}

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
        self.streams.remove(name);
        self.plain.insert(name.to_owned(), cmd);
    }

    /// Add or replace a stream command.
    pub fn add_stream(&mut self, name: &str, cmd: StreamCommand) {
        self.plain.remove(name);
        self.streams.insert(name.to_owned(), cmd);
    }
}

/// A routed request: an answer, or the first answer of a stream and its body.
enum Routed {
    Answer(Value),
    Stream(Value, StreamBody),
}

/// Command name and arguments of a request line; `None` without the owner token.
fn authorised(owner: &Secret, line: &str) -> Option<(String, Value)> {
    let mut req: Value = serde_json::from_str(line).unwrap_or(Value::Null);
    let token = req.get("token").and_then(Value::as_str).unwrap_or("");
    if !owner.matches(token) {
        return None;
    }
    let name = req.get("command").and_then(Value::as_str).unwrap_or("");
    let name = name.to_owned();
    let args = req.get_mut("args").map_or(Value::Null, Value::take);
    Some((name, args))
}

fn refused(error: &str) -> Value {
    json!({"ok": false, "error": error})
}

fn route(owner: &Secret, commands: &Commands, line: &str) -> Routed {
    let Some((name, args)) = authorised(owner, line) else {
        return Routed::Answer(refused(WRONG_TOKEN));
    };
    match commands.streams.get(&name) {
        Some(cmd) => match cmd(&args) {
            Ok((first, body)) => Routed::Stream(json!({"ok": true, "result": first}), body),
            Err(e) => Routed::Answer(refused(&e)),
        },
        None => Routed::Answer(run_plain(commands, &name, &args)),
    }
}

/// Answer one request line (commands without a stream).
#[must_use]
pub fn answer(owner: &Secret, commands: &Commands, line: &str) -> Value {
    match authorised(owner, line) {
        Some((name, args)) => run_plain(commands, &name, &args),
        None => refused(WRONG_TOKEN),
    }
}

fn run_plain(commands: &Commands, name: &str, args: &Value) -> Value {
    let Some(cmd) = commands.plain.get(name) else {
        return refused(&format!("unknown command '{name}'"));
    };
    match cmd(args) {
        Ok(r) => json!({"ok": true, "result": r}),
        Err(e) => refused(&e),
    }
}

fn serve_conn(s: TcpStream, owner: &Secret, commands: &Commands) {
    let (Ok(rs), Ok(ws)) = (s.try_clone(), s.try_clone()) else {
        return;
    };
    let mut line = Vec::new();
    // One limit for the whole request line, not per read.
    let mut r = BufReader::new(Deadline::new(rs, READ_TIMEOUT)).take(MAX_LINE);
    let routed = match r.read_until(b'\n', &mut line) {
        Ok(_) if line.ends_with(b"\n") => match std::str::from_utf8(&line) {
            Ok(text) => route(owner, commands, text.trim_end()),
            Err(_) => Routed::Answer(refused(WRONG_TOKEN)),
        },
        _ => Routed::Answer(refused(WRONG_TOKEN)),
    };
    let (a, body) = match routed {
        Routed::Answer(a) => (a, None),
        Routed::Stream(a, b) => (a, Some(b)),
    };
    let mut w = Deadline::new(ws, READ_TIMEOUT);
    if writeln!(w, "{a}").and_then(|()| w.flush()).is_err() {
        return;
    }
    if let Some(body) = body {
        if s.set_write_timeout(Some(STREAM_WRITE_TIMEOUT)).is_ok() {
            body(&mut StreamOut { s });
        }
    }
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

    #[test]
    fn a_plain_command_replaces_a_stream_and_passes_its_error() {
        let owner = Secret::random().unwrap();
        let mut c = Commands::default();
        c.add_stream("x", Arc::new(|_| Err("stream".to_owned())));
        c.add(
            "x",
            Arc::new(|a| {
                a["n"]
                    .as_u64()
                    .map(|n| json!(n))
                    .ok_or_else(|| "no n".to_owned())
            }),
        );
        let ask = |args: Value| {
            let line = json!({"token": owner.expose(), "command": "x", "args": args});
            // `route` asks the stream commands first: the stream must be gone.
            match route(&owner, &c, &line.to_string()) {
                Routed::Answer(a) => a,
                Routed::Stream(a, _) => a,
            }
        };
        assert_eq!(ask(json!({"n": 4})), json!({"ok": true, "result": 4}));
        assert_eq!(ask(json!({})), json!({"ok": false, "error": "no n"}));
    }
}
