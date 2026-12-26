// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! A stream with one time limit for the whole exchange, not per `read` or `write`: a peer
//! that sends one byte at a time cannot keep a connection open.

use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

/// A socket whose read and write time limits can be set.
pub trait Timed {
    /// Time limit of the next reads.
    ///
    /// # Errors
    /// I/O error.
    fn read_limit(&self, d: Duration) -> io::Result<()>;
    /// Time limit of the next writes.
    ///
    /// # Errors
    /// I/O error.
    fn write_limit(&self, d: Duration) -> io::Result<()>;
}

impl Timed for std::net::TcpStream {
    fn read_limit(&self, d: Duration) -> io::Result<()> {
        self.set_read_timeout(Some(d))
    }
    fn write_limit(&self, d: Duration) -> io::Result<()> {
        self.set_write_timeout(Some(d))
    }
}

#[cfg(unix)]
impl Timed for std::os::unix::net::UnixStream {
    fn read_limit(&self, d: Duration) -> io::Result<()> {
        self.set_read_timeout(Some(d))
    }
    fn write_limit(&self, d: Duration) -> io::Result<()> {
        self.set_write_timeout(Some(d))
    }
}

/// `S` with an end time; every read and write after it fails with `TimedOut`.
pub struct Deadline<S> {
    s: S,
    end: Instant,
}

impl<S: Timed> Deadline<S> {
    /// Limit `s` to `limit` from now.
    pub fn new(s: S, limit: Duration) -> Self {
        Self {
            s,
            end: Instant::now() + limit,
        }
    }

    fn left(&self) -> io::Result<Duration> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "time limit reached",
            ));
        }
        Ok(left)
    }
}

impl<S: Timed + Read> Read for Deadline<S> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.left()?;
        self.s.read_limit(left)?;
        self.s.read(buf)
    }
}

impl<S: Timed + Write> Write for Deadline<S> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let left = self.left()?;
        self.s.write_limit(left)?;
        self.s.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.s.flush()
    }
}

/// Decrements a counter when dropped, also when a thread unwinds.
pub struct Slot<'a>(pub &'a std::sync::atomic::AtomicUsize);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    #[test]
    fn dripping_peer_is_cut_off() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut c = TcpStream::connect(addr).unwrap();
            for _ in 0..50 {
                if c.write_all(b"x").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        });
        let (s, _) = l.accept().unwrap();
        let mut d = Deadline::new(s, Duration::from_millis(300));
        let t = Instant::now();
        let mut buf = Vec::new();
        let e = d.read_to_end(&mut buf).unwrap_err();
        assert!(
            matches!(
                e.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ),
            "{e}"
        );
        assert!(t.elapsed() < Duration::from_secs(1));
        assert!(!buf.is_empty(), "bytes before the limit are kept");
    }
}
