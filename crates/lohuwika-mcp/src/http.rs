// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! MCP over HTTP (Streamable HTTP, JSON answers only): `POST /mcp` on `127.0.0.1`.
//!
//! Every request is checked in this order, before any tool runs:
//! 1. a request with an `Origin` header (browser): 403 `forbidden origin`;
//! 2. no `Authorization: Bearer <session token>`, or another token: 401
//!    `missing or wrong token`;
//! 3. path other than `/mcp`: 404; method other than `POST`: 405;
//! 4. body: `Content-Length` needed, at most [`MAX_BODY`] bytes.
//!
//! One request per connection (`Connection: close`).

use crate::deadline::{Deadline, Slot};
use crate::server::Server;
use crate::token::Secret;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Largest request head (request line and headers).
pub const MAX_HEAD: u64 = 16 * 1024;
/// Most header lines.
pub const MAX_HEADERS: usize = 100;
/// Largest request body (memory guard; answers have no limit).
pub const MAX_BODY: u64 = 16 * 1024 * 1024;
/// Most connections served at the same time.
pub const MAX_CONNECTIONS: usize = 32;
/// Time limit for reading a whole request.
pub const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Time limit for writing a whole answer.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(300);
/// Body of 401 answers.
pub const UNAUTHORIZED: &str = "missing or wrong token";
/// Body of 403 answers.
pub const FORBIDDEN_ORIGIN: &str = "forbidden origin";

/// Check the `--http` address: only `127.0.0.1:<port>`.
///
/// # Errors
/// `refusing to bind <host>: only 127.0.0.1 is allowed` or `invalid port '<p>'`.
///
/// ```
/// use lohuwika_mcp::http::check_bind;
/// assert_eq!(check_bind("127.0.0.1:7000").unwrap().port(), 7000);
/// assert_eq!(
///     check_bind("0.0.0.0:7000").unwrap_err(),
///     "refusing to bind 0.0.0.0: only 127.0.0.1 is allowed"
/// );
/// ```
pub fn check_bind(text: &str) -> Result<SocketAddrV4, String> {
    let (host, port) = text.rsplit_once(':').unwrap_or((text, ""));
    if host != "127.0.0.1" {
        let host = if host.is_empty() { text } else { host };
        return Err(format!(
            "refusing to bind {host}: only 127.0.0.1 is allowed"
        ));
    }
    let port: u16 = port.parse().map_err(|_| format!("invalid port '{port}'"))?;
    Ok(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
}

/// A parsed request head.
#[derive(Debug, Default)]
struct Head {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
}

impl Head {
    fn all(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

/// An answer: status, reason, body, extra headers.
type Reply = (
    u16,
    &'static str,
    String,
    &'static str,
    Vec<(&'static str, String)>,
);

fn text_reply(code: u16, reason: &'static str, body: &str) -> Reply {
    (
        code,
        reason,
        body.to_owned(),
        "text/plain; charset=utf-8",
        Vec::new(),
    )
}

fn read_head<R: BufRead>(r: &mut R) -> Result<Head, Reply> {
    let mut origin = false;
    read_head_inner(r, &mut origin).map_err(|e| {
        // A browser request is refused as such, even when its head is broken.
        if origin {
            text_reply(403, "Forbidden", FORBIDDEN_ORIGIN)
        } else {
            e
        }
    })
}

fn read_head_inner<R: BufRead>(r: &mut R, origin: &mut bool) -> Result<Head, Reply> {
    let bad = || text_reply(400, "Bad Request", "bad request");
    let mut lim = r.take(MAX_HEAD);
    let mut head = Head::default();
    let mut first = true;
    loop {
        let mut line = String::new();
        let n = lim.read_line(&mut line).map_err(|_| bad())?;
        if n == 0 || !line.ends_with('\n') {
            return Err(if lim.limit() == 0 {
                text_reply(
                    431,
                    "Request Header Fields Too Large",
                    "request head too large",
                )
            } else {
                bad()
            });
        }
        let line = line.trim_end_matches('\n').trim_end_matches('\r');
        if first {
            let mut p = line.split(' ');
            let (Some(m), Some(t), Some(v), None) = (p.next(), p.next(), p.next(), p.next()) else {
                return Err(bad());
            };
            if m.is_empty() || t.is_empty() || !(v == "HTTP/1.1" || v == "HTTP/1.0") {
                return Err(bad());
            }
            head.method = m.to_owned();
            head.target = t.to_owned();
            first = false;
            continue;
        }
        if line.is_empty() {
            return Ok(head);
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(bad());
        };
        if name.trim().eq_ignore_ascii_case("origin") {
            *origin = true;
        }
        if name.is_empty()
            || name
                .bytes()
                .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
        {
            return Err(bad());
        }
        if head.headers.len() >= MAX_HEADERS {
            return Err(text_reply(
                431,
                "Request Header Fields Too Large",
                "request head too large",
            ));
        }
        head.headers
            .push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
}

fn authorized(head: &Head, token: &Secret) -> bool {
    let auth = head.all("authorization");
    let [value] = auth.as_slice() else {
        return false;
    };
    let Some((scheme, cred)) = value.split_once(' ') else {
        return false;
    };
    scheme.eq_ignore_ascii_case("bearer") && token.matches(cred.trim())
}

/// Decide the answer for one request on `s`.
fn respond<R: BufRead>(r: &mut R, server: &Server, token: &Secret) -> Reply {
    let head = match read_head(r) {
        Ok(h) => h,
        Err(reply) => return reply,
    };
    if !head.all("origin").is_empty() {
        return text_reply(403, "Forbidden", FORBIDDEN_ORIGIN);
    }
    if !authorized(&head, token) {
        let mut rep = text_reply(401, "Unauthorized", UNAUTHORIZED);
        rep.4.push(("WWW-Authenticate", "Bearer".into()));
        return rep;
    }
    let path = head.target.split('?').next().unwrap_or("");
    if path != "/mcp" {
        return text_reply(404, "Not Found", "not found");
    }
    if head.method != "POST" {
        let mut rep = text_reply(405, "Method Not Allowed", "method not allowed");
        rep.4.push(("Allow", "POST".into()));
        return rep;
    }
    if !head.all("transfer-encoding").is_empty() {
        return text_reply(411, "Length Required", "length required");
    }
    let len = match head.all("content-length").as_slice() {
        [] => return text_reply(411, "Length Required", "length required"),
        [v] if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => match v.parse::<u64>() {
            Ok(n) => n,
            Err(_) => return text_reply(400, "Bad Request", "bad request"),
        },
        _ => return text_reply(400, "Bad Request", "bad request"),
    };
    if len > MAX_BODY {
        return text_reply(413, "Content Too Large", "request too large");
    }
    let mut body = Vec::new();
    if r.take(len).read_to_end(&mut body).is_err() || body.len() as u64 != len {
        return text_reply(400, "Bad Request", "bad request");
    }
    let text = String::from_utf8_lossy(&body);
    match server.handle(&text) {
        Some(answer) => (200, "OK", answer, "application/json", Vec::new()),
        None => (
            202,
            "Accepted",
            String::new(),
            "text/plain; charset=utf-8",
            Vec::new(),
        ),
    }
}

fn write_reply<W: Write>(s: &mut W, rep: &Reply) {
    let (code, reason, body, ctype, extra) = rep;
    let mut h = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n\
         Connection: close\r\nCache-Control: no-store\r\n",
        body.len()
    );
    for (k, v) in extra {
        h.push_str(&format!("{k}: {v}\r\n"));
    }
    h.push_str("\r\n");
    let _ = s.write_all(h.as_bytes());
    let _ = s.write_all(body.as_bytes());
    let _ = s.flush();
}

fn serve_conn(s: TcpStream, server: &Server, token: &Secret) {
    let Ok(rs) = s.try_clone() else { return };
    // One limit for the whole request, not per read.
    let mut r = BufReader::new(Deadline::new(rs, READ_TIMEOUT));
    let rep = respond(&mut r, server, token);
    let Ok(ws) = s.try_clone() else { return };
    write_reply(&mut Deadline::new(ws, WRITE_TIMEOUT), &rep);
    let _ = s.shutdown(std::net::Shutdown::Both);
}

/// Bind the checked address.
///
/// # Errors
/// `cannot listen on <addr>: <reason>`.
pub fn bind(addr: SocketAddrV4) -> Result<TcpListener, String> {
    TcpListener::bind(addr).map_err(|e| format!("cannot listen on {addr}: {e}"))
}

/// The bound address.
///
/// # Errors
/// I/O error text.
pub fn local_addr(l: &TcpListener) -> Result<SocketAddr, String> {
    l.local_addr().map_err(|e| e.to_string())
}

/// Serve until the process ends. One thread per connection, at most
/// [`MAX_CONNECTIONS`]; more get 503.
pub fn serve(l: &TcpListener, server: &Arc<Server>, token: &Arc<Secret>) {
    let active = Arc::new(AtomicUsize::new(0));
    for s in l.incoming() {
        let Ok(s) = s else {
            // For example too many open files: do not spin.
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            write_reply(
                &mut Deadline::new(s, Duration::from_secs(1)),
                &text_reply(503, "Service Unavailable", "too many connections"),
            );
            continue;
        }
        let (server, token, active) = (Arc::clone(server), Arc::clone(token), Arc::clone(&active));
        std::thread::spawn(move || {
            // Released also when a tool panics.
            let _slot = Slot(&active);
            serve_conn(s, &server, &token);
        });
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::server::Config;
    use std::io::Cursor;

    fn run(req: &str, token: &Secret) -> Reply {
        let server = Server::new(Config::from_env());
        respond(&mut Cursor::new(req.as_bytes().to_vec()), &server, token)
    }

    #[test]
    fn bind_only_loopback_v4() {
        for (t, host) in [
            ("0.0.0.0:7000", "0.0.0.0"),
            ("localhost:7000", "localhost"),
            ("[::1]:7000", "[::1]"),
            ("192.168.1.2:80", "192.168.1.2"),
            ("7000", "7000"),
        ] {
            assert_eq!(
                check_bind(t).unwrap_err(),
                format!("refusing to bind {host}: only 127.0.0.1 is allowed")
            );
        }
        assert_eq!(check_bind("127.0.0.1:x").unwrap_err(), "invalid port 'x'");
        assert_eq!(check_bind("127.0.0.1:0").unwrap().port(), 0);
    }

    #[test]
    fn head_errors() {
        let t = Secret::random().unwrap();
        assert_eq!(run("garbage\r\n\r\n", &t).0, 400);
        assert_eq!(run("POST /mcp HTTP/1.1\r\nbad header\r\n\r\n", &t).0, 400);
        assert_eq!(run("POST /mcp HTTP/1.1\r\n", &t).0, 400);
        let big = format!("POST /mcp HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(20_000));
        assert_eq!(run(&big, &t).0, 431);
        let many: String = (0..=MAX_HEADERS).map(|i| format!("X{i}: a\r\n")).collect();
        assert_eq!(run(&format!("POST /mcp HTTP/1.1\r\n{many}\r\n"), &t).0, 431);
    }

    #[test]
    fn checks_in_order() {
        let t = Secret::random().unwrap();
        let auth = format!("Authorization: Bearer {}\r\n", t.expose());
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let req = |extra: &str, path: &str, method: &str| {
            format!(
                "{method} {path} HTTP/1.1\r\nHost: x\r\n{extra}Content-Length: {}\r\n\r\n{body}",
                body.len()
            )
        };
        let r = run(&req(&auth, "/mcp", "POST"), &t);
        assert_eq!(
            (r.0, r.2.as_str()),
            (200, r#"{"id":1,"jsonrpc":"2.0","result":{}}"#)
        );
        let r = run(&req(&format!("Origin: null\r\n{auth}"), "/mcp", "POST"), &t);
        assert_eq!((r.0, r.2.as_str()), (403, FORBIDDEN_ORIGIN));
        let r = run(&req("Origin: https://example.org\r\n", "/mcp", "POST"), &t);
        assert_eq!(r.0, 403);
        let r = run(&req("Authorization: bearer x\r\n", "/mcp", "POST"), &t);
        assert_eq!((r.0, r.2.as_str()), (401, UNAUTHORIZED));
        let r = run(&req(&format!("{auth}{auth}"), "/mcp", "POST"), &t);
        assert_eq!(r.0, 401, "two Authorization headers");
        let r = run(&req("", "/other", "POST"), &t);
        assert_eq!(r.0, 401, "token before path");
        assert_eq!(run(&req(&auth, "/other", "POST"), &t).0, 404);
        assert_eq!(run(&req(&auth, "/mcp", "GET"), &t).0, 405);
        let te = format!("POST /mcp HTTP/1.1\r\n{auth}Transfer-Encoding: chunked\r\n\r\n");
        assert_eq!(run(&te, &t).0, 411);
        let nolen = format!("POST /mcp HTTP/1.1\r\n{auth}\r\n");
        assert_eq!(run(&nolen, &t).0, 411);
        let huge = format!(
            "POST /mcp HTTP/1.1\r\n{auth}Content-Length: {}\r\n\r\n",
            MAX_BODY + 1
        );
        assert_eq!(run(&huge, &t).2, "request too large");
        let plus = format!("POST /mcp HTTP/1.1\r\n{auth}Content-Length: +2\r\n\r\n{{}}");
        assert_eq!(run(&plus, &t).0, 400);
        let broken =
            format!("POST /mcp HTTP/1.1\r\nOrigin: https://example.org\r\n{auth}bad line\r\n\r\n");
        assert_eq!(
            run(&broken, &t).2,
            FORBIDDEN_ORIGIN,
            "Origin wins over a broken head"
        );
        let short = format!("POST /mcp HTTP/1.1\r\n{auth}Content-Length: 50\r\n\r\n{{}}");
        assert_eq!(run(&short, &t).0, 400);
        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        let n = format!(
            "POST /mcp HTTP/1.1\r\n{auth}Content-Length: {}\r\n\r\n{note}",
            note.len()
        );
        assert_eq!(run(&n, &t).0, 202);
    }
}
