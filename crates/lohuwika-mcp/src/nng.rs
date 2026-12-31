// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Client side of the NNG scalability protocol REQ/REP over the IPC transport: the socket
//! KiCad's API server listens on (`ipc://<temp>/kicad/api.sock`).
//!
//! Wire format (NNG, SP over IPC):
//! - Handshake, both sides: `00 53 50 00` (`\0SP\0`), protocol number as 16-bit big endian
//!   (REQ0 `0x0030`, REP0 `0x0031`), two reserved zero bytes.
//! - Every message: one byte `0x01`, payload length as 64-bit big endian, payload.
//! - REQ payload: 32-bit big-endian request id with the high bit set, then the body.
//!   REP payload: the same id, then the body.
//!
//! Unix: Unix domain socket. Windows: named pipe `\\.\pipe\<path>`.

use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// SP protocol number of REQ version 0.
pub const PROTO_REQ0: u16 = 0x30;
/// SP protocol number of REP version 0.
pub const PROTO_REP0: u16 = 0x31;
/// Largest reply accepted (memory guard against a broken peer, not an answer limit).
pub const MAX_REPLY_BYTES: u64 = 1 << 31;

/// The 8 handshake bytes for `proto`.
///
/// ```
/// assert_eq!(lohuwika_mcp::nng::handshake(0x30), [0, b'S', b'P', 0, 0, 0x30, 0, 0]);
/// ```
#[must_use]
pub fn handshake(proto: u16) -> [u8; 8] {
    let p = proto.to_be_bytes();
    [0, b'S', b'P', 0, p[0], p[1], 0, 0]
}

/// Failure of one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcError {
    /// No server at the path (missing socket, refused connection).
    NotListening,
    /// The server closed the connection before the reply was complete.
    Closed,
    /// No reply within the time limit.
    Timeout,
    /// The peer does not speak NNG REP over IPC.
    Protocol(String),
    /// A program of another user listens at the path; nothing was sent (LoHuWiKa#351).
    Foreign,
    /// Other I/O error.
    Io(String),
}

fn io_error(e: &io::Error) -> IpcError {
    match e.kind() {
        io::ErrorKind::UnexpectedEof
        | io::ErrorKind::ConnectionReset
        | io::ErrorKind::ConnectionAborted
        | io::ErrorKind::BrokenPipe => IpcError::Closed,
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => IpcError::Timeout,
        _ => IpcError::Io(e.to_string()),
    }
}

fn connect_error(e: &io::Error) -> IpcError {
    // Windows: ERROR_INVALID_NAME (123) for a pipe name that cannot exist.
    if cfg!(windows) && e.raw_os_error() == Some(123) {
        return IpcError::NotListening;
    }
    match e.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => IpcError::NotListening,
        _ => IpcError::Io(e.to_string()),
    }
}

/// Windows: ERROR_PIPE_BUSY (231), all pipe instances busy for a moment.
#[cfg(windows)]
fn open_pipe(name: &std::ffi::OsStr, until: std::time::Instant) -> io::Result<std::fs::File> {
    loop {
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(name)
        {
            Err(e) if e.raw_os_error() == Some(231) && std::time::Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(20));
            }
            r => return r,
        }
    }
}

static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// Handshake, one request, one reply on an open connection. Returns the reply body.
///
/// # Errors
/// [`IpcError`]; a reply with another request id or a bad header is a protocol error.
pub fn exchange<S: Read + Write>(s: &mut S, body: &[u8]) -> Result<Vec<u8>, IpcError> {
    let id = 0x8000_0000 | (NEXT_ID.fetch_add(1, Ordering::Relaxed) & 0x7fff_ffff);
    exchange_with_id(s, id, body)
}

fn exchange_with_id<S: Read + Write>(s: &mut S, id: u32, body: &[u8]) -> Result<Vec<u8>, IpcError> {
    s.write_all(&handshake(PROTO_REQ0))
        .map_err(|e| io_error(&e))?;
    let mut peer = [0u8; 8];
    s.read_exact(&mut peer).map_err(|e| io_error(&e))?;
    if peer != handshake(PROTO_REP0) {
        return Err(IpcError::Protocol(
            "peer is not an NNG REP socket (wrong handshake)".into(),
        ));
    }
    let mut msg = Vec::with_capacity(13 + body.len());
    msg.push(1);
    msg.extend_from_slice(&(4 + body.len() as u64).to_be_bytes());
    msg.extend_from_slice(&id.to_be_bytes());
    msg.extend_from_slice(body);
    s.write_all(&msg).map_err(|e| io_error(&e))?;
    s.flush().map_err(|e| io_error(&e))?;

    let mut head = [0u8; 9];
    s.read_exact(&mut head).map_err(|e| io_error(&e))?;
    if head[0] != 1 {
        return Err(IpcError::Protocol(format!(
            "unexpected message type {}",
            head[0]
        )));
    }
    let mut len8 = [0u8; 8];
    len8.copy_from_slice(&head[1..]);
    let len = u64::from_be_bytes(len8);
    if !(4..=MAX_REPLY_BYTES).contains(&len) {
        return Err(IpcError::Protocol(format!("bad reply length {len}")));
    }
    // Grow with the data, never allocate the announced size up front.
    let mut payload = Vec::new();
    (&mut *s)
        .take(len)
        .read_to_end(&mut payload)
        .map_err(|e| io_error(&e))?;
    if (payload.len() as u64) < len {
        return Err(IpcError::Closed);
    }
    if payload[..4] != id.to_be_bytes() {
        return Err(IpcError::Protocol("reply has another request id".into()));
    }
    payload.drain(..4);
    Ok(payload)
}

/// Connect to `path`, send `body`, wait at most `timeout` for the reply. Only a server of the
/// current user gets a byte, checked on the connected socket.
///
/// # Errors
/// [`IpcError`].
#[cfg(unix)]
pub fn call(path: &Path, body: &[u8], timeout: Duration) -> Result<Vec<u8>, IpcError> {
    call_as(path, body, timeout, nix::unistd::geteuid().as_raw())
}

/// [`call`] as the user `own`.
#[cfg(unix)]
fn call_as(path: &Path, body: &[u8], timeout: Duration, own: u32) -> Result<Vec<u8>, IpcError> {
    use std::os::unix::net::UnixStream;
    let s = UnixStream::connect(path).map_err(|e| connect_error(&e))?;
    if crate::peer::user(&s).map_err(|e| io_error(&e))? != own {
        return Err(IpcError::Foreign);
    }
    // One limit for the whole request: a peer that drips bytes is cut off too.
    let mut s = crate::deadline::Deadline::new(s, timeout);
    exchange(&mut s, body)
}

/// Does something listen at `path`? Connects and closes; sends nothing.
#[cfg(unix)]
#[must_use]
pub fn listening(path: &Path) -> bool {
    std::os::unix::net::UnixStream::connect(path).is_ok()
}

/// Does something listen at `path`? Opens and closes the pipe; sends nothing.
#[cfg(windows)]
#[must_use]
pub fn listening(path: &Path) -> bool {
    let mut name = std::ffi::OsString::from(r"\\.\pipe\");
    name.push(path.as_os_str());
    open_pipe(&name, std::time::Instant::now() + Duration::from_secs(1)).is_ok()
}

/// Connect to `path`, send `body`, wait at most `timeout` for the reply. Only a server of the
/// current user gets a byte, checked on the open pipe. The pipe has no time limit of its own: the request runs in a thread; after the limit the thread is left
/// to end when the pipe closes.
///
/// # Errors
/// [`IpcError`].
#[cfg(windows)]
pub fn call(path: &Path, body: &[u8], timeout: Duration) -> Result<Vec<u8>, IpcError> {
    let mut name = std::ffi::OsString::from(r"\\.\pipe\");
    name.push(path.as_os_str());
    let body = body.to_vec();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let until = std::time::Instant::now() + Duration::from_secs(1).min(timeout);
        let r = open_pipe(&name, until)
            .map_err(|e| connect_error(&e))
            .and_then(|mut f| {
                if crate::peer::is_own_server(&f) {
                    exchange(&mut f, &body)
                } else {
                    Err(IpcError::Foreign)
                }
            });
        let _ = tx.send(r);
    });
    match rx.recv_timeout(timeout) {
        Ok(r) => r,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(IpcError::Timeout),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(IpcError::Closed),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// In-memory peer: reads what the client writes, answers with `reply`.
    struct Peer {
        written: Vec<u8>,
        reply: Cursor<Vec<u8>>,
    }

    impl Read for Peer {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.reply.read(buf)
        }
    }

    impl Write for Peer {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn reply_for(id: [u8; 4], body: &[u8], head: [u8; 8]) -> Vec<u8> {
        let mut r = head.to_vec();
        r.push(1);
        r.extend_from_slice(&(4 + body.len() as u64).to_be_bytes());
        r.extend_from_slice(&id);
        r.extend_from_slice(body);
        r
    }

    #[test]
    fn request_frame_and_reply() {
        let id = 0x8000_0007u32;
        let mut p = Peer {
            written: Vec::new(),
            reply: Cursor::new(reply_for(id.to_be_bytes(), b"xyz", handshake(PROTO_REP0))),
        };
        assert_eq!(exchange_with_id(&mut p, id, b"abc").unwrap(), b"xyz");
        let mut want = handshake(PROTO_REQ0).to_vec();
        want.push(1);
        want.extend_from_slice(&7u64.to_be_bytes());
        want.extend_from_slice(&[0x80, 0, 0, 7]);
        want.extend_from_slice(b"abc");
        assert_eq!(p.written, want);
    }

    #[test]
    fn ids_have_the_high_bit() {
        let mut p = Peer {
            written: Vec::new(),
            reply: Cursor::new(handshake(PROTO_REP0).to_vec()),
        };
        assert_eq!(exchange(&mut p, b"abc"), Err(IpcError::Closed));
        assert_eq!(p.written[17] & 0x80, 0x80);
    }

    #[test]
    fn wrong_peer_is_refused() {
        let mut p = Peer {
            written: Vec::new(),
            reply: Cursor::new(handshake(PROTO_REQ0).to_vec()),
        };
        assert_eq!(
            exchange(&mut p, b""),
            Err(IpcError::Protocol(
                "peer is not an NNG REP socket (wrong handshake)".into()
            ))
        );
        let mut bad = handshake(PROTO_REP0).to_vec();
        bad.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0, 0, 4]);
        let mut p = Peer {
            written: Vec::new(),
            reply: Cursor::new(bad),
        };
        assert_eq!(
            exchange(&mut p, b""),
            Err(IpcError::Protocol("unexpected message type 2".into()))
        );
        let mut short = handshake(PROTO_REP0).to_vec();
        short.push(1);
        short.extend_from_slice(&3u64.to_be_bytes());
        let mut p = Peer {
            written: Vec::new(),
            reply: Cursor::new(short),
        };
        assert_eq!(
            exchange(&mut p, b""),
            Err(IpcError::Protocol("bad reply length 3".into()))
        );
        let mut p = Peer {
            written: Vec::new(),
            reply: Cursor::new(reply_for([0, 0, 0, 1], b"", handshake(PROTO_REP0))),
        };
        assert_eq!(
            exchange(&mut p, b""),
            Err(IpcError::Protocol("reply has another request id".into()))
        );
    }

    #[test]
    fn huge_announced_length_is_not_allocated() {
        let mut r = handshake(PROTO_REP0).to_vec();
        r.push(1);
        r.extend_from_slice(&MAX_REPLY_BYTES.to_be_bytes());
        r.extend_from_slice(&[0x80, 0, 0, 9, 1, 2]);
        let mut p = Peer {
            written: Vec::new(),
            reply: Cursor::new(r),
        };
        assert_eq!(
            exchange_with_id(&mut p, 0x8000_0009, b""),
            Err(IpcError::Closed)
        );
    }

    #[cfg(unix)]
    #[test]
    fn missing_socket_is_not_listening() {
        let p = std::env::temp_dir().join("lohuwika-mcp-no-such-socket-4711.sock");
        assert_eq!(
            call(&p, b"", Duration::from_secs(1)),
            Err(IpcError::NotListening)
        );
        assert!(!listening(&p));
    }

    /// LoHuWiKa#026: the check for a listener sends no byte.
    #[cfg(unix)]
    #[test]
    fn listening_sends_nothing() {
        let p = std::env::temp_dir().join(format!("lohuwika-mcp-l{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let l = std::os::unix::net::UnixListener::bind(&p).unwrap();
        // Without a connection `accept` fails and does not wait for ever.
        l.set_nonblocking(true).unwrap();
        assert!(listening(&p));
        let mut got = Vec::new();
        l.accept().unwrap().0.read_to_end(&mut got).unwrap();
        assert!(got.is_empty());
        drop(l);
        // TC-376-1: a program that another test starts holds a copy of the socket until its `exec`.
        let end = std::time::Instant::now() + Duration::from_secs(5);
        while listening(&p) {
            assert!(
                std::time::Instant::now() < end,
                "socket file without a listener"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::remove_file(&p).unwrap();
    }

    /// LoHuWiKa#351: a server of another user gets no byte, the own one the request.
    #[cfg(unix)]
    #[test]
    fn a_server_of_another_user_gets_nothing() {
        use std::os::unix::net::UnixListener;
        let path = std::env::temp_dir().join(format!("lohuwika-351-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let l = UnixListener::bind(&path).unwrap();
        let own = nix::unistd::geteuid().as_raw();
        let server = std::thread::spawn(move || {
            let received = |l: &UnixListener| {
                let (mut s, _) = l.accept().unwrap();
                s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
                let mut got = [0; 8];
                let n = s.read(&mut got).unwrap();
                got[..n].to_vec()
            };
            [received(&l), received(&l)]
        });
        let limit = Duration::from_secs(10);
        let r = call_as(&path, b"secret", limit, own.wrapping_add(1));
        assert_eq!(r, Err(IpcError::Foreign));
        // The own server closes after the handshake of the client.
        assert_eq!(call(&path, b"secret", limit), Err(IpcError::Closed));
        assert_eq!(
            server.join().unwrap(),
            [vec![], handshake(PROTO_REQ0).to_vec()]
        );
        std::fs::remove_file(&path).unwrap();
    }
}
