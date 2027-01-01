// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Transport (DRAFT section 2): `tcp:<host>:<port>` on loopback, `unix:<path>`; framing
//! (section 3) with the timeouts of 3.3.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use crate::error::io_text;
use crate::value::{from_cbor, from_json, to_cbor, to_json, Value};

/// Largest payload or line, bytes (DRAFT 3.1, 3.2).
pub const MAX_FRAME: usize = 1_048_576;
/// `T_FRAME`: first to last byte of a frame.
pub const T_FRAME: Duration = Duration::from_millis(1000);
/// `T_BYE`: after `bye`, wait this long for the other side to close.
pub const T_BYE: Duration = Duration::from_millis(1000);
/// After a failed send: read at most this long what the other side sent before it closed.
pub const T_REST: Duration = Duration::from_millis(1000);
/// `T_HELLO`.
pub const T_HELLO: Duration = Duration::from_millis(5000);
/// Longest wait for a TCP connection.
pub const T_CONNECT: Duration = Duration::from_millis(5000);

/// Encoding of a connection (DRAFT section 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Length-prefixed CBOR (default).
    Cbor,
    /// JSON lines.
    Json,
}

impl Encoding {
    /// `cbor` or `json`.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "cbor" => Some(Self::Cbor),
            "json" => Some(Self::Json),
            _ => None,
        }
    }
}

/// Parsed endpoint address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Address {
    Tcp(String),
    Unix(String),
}

impl Address {
    /// `tcp:<host>:<port>` (host `127.0.0.1`, `localhost` or `[::1]`) or `unix:<path>`.
    ///
    /// # Errors
    /// The reason, for the config error message.
    pub fn parse(s: &str) -> Result<Self, String> {
        if let Some(rest) = s.strip_prefix("tcp:") {
            let Some((host, port)) = rest.rsplit_once(':') else {
                return Err(format!("address '{s}' needs a port: tcp:127.0.0.1:<port>"));
            };
            if port.parse::<u16>().map_or(true, |p| p == 0) {
                return Err(format!("address '{s}': port must be 1 to 65535"));
            }
            if !matches!(host, "127.0.0.1" | "[::1]" | "localhost") {
                return Err(format!(
                    "address '{s}': only loopback hosts 127.0.0.1, [::1] and localhost"
                ));
            }
            return Ok(Self::Tcp(rest.to_owned()));
        }
        if let Some(path) = s.strip_prefix("unix:") {
            if path.is_empty() {
                return Err(format!("address '{s}' needs a path: unix:<path>"));
            }
            return Ok(Self::Unix(path.to_owned()));
        }
        Err(format!("address '{s}' must start with 'tcp:' or 'unix:'"))
    }
}

/// Byte stream to an endpoint.
pub enum Stream {
    Tcp(TcpStream),
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixStream),
}

impl Stream {
    /// Connect to `address`.
    ///
    /// # Errors
    /// The I/O error (reason of E1020).
    pub fn connect(address: &Address) -> io::Result<Self> {
        match address {
            Address::Tcp(hostport) => {
                let addrs: Vec<SocketAddr> = hostport.to_socket_addrs()?.collect();
                let mut last = io::Error::new(io::ErrorKind::NotFound, "no address");
                for a in addrs {
                    match TcpStream::connect_timeout(&a, T_CONNECT) {
                        Ok(s) => {
                            let _ = s.set_nodelay(true);
                            return Ok(Self::Tcp(s));
                        }
                        Err(e) => last = e,
                    }
                }
                Err(last)
            }
            #[cfg(unix)]
            Address::Unix(path) => Ok(Self::Unix(std::os::unix::net::UnixStream::connect(path)?)),
            #[cfg(not(unix))]
            Address::Unix(_) => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "unix sockets are not available on this system",
            )),
        }
    }

    fn set_read_timeout(&self, d: Option<Duration>) -> io::Result<()> {
        match self {
            Self::Tcp(s) => s.set_read_timeout(d),
            #[cfg(unix)]
            Self::Unix(s) => s.set_read_timeout(d),
        }
    }

    /// Close both directions.
    pub fn shutdown(&self) {
        match self {
            Self::Tcp(s) => {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
            #[cfg(unix)]
            Self::Unix(s) => {
                let _ = s.shutdown(std::net::Shutdown::Both);
            }
        }
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(s) => s.read(buf),
            #[cfg(unix)]
            Self::Unix(s) => s.read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Tcp(s) => s.write(buf),
            #[cfg(unix)]
            Self::Unix(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Tcp(s) => s.flush(),
            #[cfg(unix)]
            Self::Unix(s) => s.flush(),
        }
    }
}

/// Why no message was read.
#[derive(Debug, PartialEq)]
pub enum ReadError {
    /// The deadline passed before the first byte of a frame.
    Timeout,
    /// `T_FRAME` passed inside a frame.
    FrameTimeout,
    /// End of stream before the first byte of a frame (`true`: inside a frame).
    Closed(bool),
    /// Other I/O error.
    Io(String),
    /// `P0004` detail or `P0005` (`None`).
    Malformed(Option<String>),
}

/// Frame reader and writer of one connection.
pub struct Wire {
    pub stream: Stream,
    pub encoding: Encoding,
    buf: Vec<u8>,
    /// After a failed send: no read waits past this time.
    end: Option<Instant>,
    /// Time without anything to read: the other side works (LoHuWiKa#364).
    pub waited: Duration,
}

impl Wire {
    #[must_use]
    pub fn new(stream: Stream, encoding: Encoding) -> Self {
        Self {
            stream,
            encoding,
            buf: Vec::new(),
            end: None,
            waited: Duration::ZERO,
        }
    }

    /// Send one message.
    ///
    /// # Errors
    /// I/O error.
    pub fn send(&mut self, v: &Value) -> io::Result<()> {
        let bytes = match self.encoding {
            Encoding::Cbor => {
                let payload = to_cbor(v);
                let mut b = (payload.len() as u32).to_be_bytes().to_vec();
                b.extend_from_slice(&payload);
                b
            }
            Encoding::Json => {
                let mut b = to_json(v).into_bytes();
                b.push(b'\n');
                b
            }
        };
        self.stream.write_all(&bytes)?;
        self.stream.flush()
    }

    /// Fill `self.buf` up to `n` bytes. `deadline` before the first byte of the frame,
    /// `T_FRAME` after it.
    fn fill(
        &mut self,
        n: usize,
        deadline: Option<Instant>,
        frame_start: &mut Option<Instant>,
    ) -> Result<(), ReadError> {
        let mut chunk = [0_u8; 8192];
        while self.buf.len() < n {
            self.read_some(&mut chunk, deadline, frame_start)?;
        }
        Ok(())
    }

    fn read_some(
        &mut self,
        chunk: &mut [u8],
        deadline: Option<Instant>,
        frame_start: &mut Option<Instant>,
    ) -> Result<(), ReadError> {
        let limit = match *frame_start {
            Some(t0) => Some(t0 + T_FRAME),
            None => deadline,
        };
        let limit = match (limit, self.end) {
            (Some(l), Some(end)) => Some(l.min(end)),
            (l, end) => l.or(end),
        };
        let wait = match limit {
            Some(l) => {
                let now = Instant::now();
                if now >= l {
                    return Err(if frame_start.is_some() {
                        ReadError::FrameTimeout
                    } else {
                        ReadError::Timeout
                    });
                }
                Some((l - now).max(Duration::from_millis(1)))
            }
            None => None,
        };
        self.stream
            .set_read_timeout(wait)
            .map_err(|e| ReadError::Io(io_text(&e)))?;
        let begin = Instant::now();
        let read = self.stream.read(chunk);
        self.waited += begin.elapsed();
        match read {
            Ok(0) => Err(ReadError::Closed(frame_start.is_some())),
            Ok(k) => {
                if frame_start.is_none() {
                    *frame_start = Some(Instant::now());
                }
                self.buf.extend_from_slice(&chunk[..k]);
                Ok(())
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(())
            }
            Err(e) => Err(ReadError::Io(io_text(&e))),
        }
    }

    /// Read one message. `deadline`: until the first byte of the frame (`None`: wait).
    ///
    /// # Errors
    /// See [`ReadError`].
    pub fn read(&mut self, deadline: Option<Instant>) -> Result<Value, ReadError> {
        let mut frame_start = if self.buf.is_empty() {
            None
        } else {
            Some(Instant::now())
        };
        match self.encoding {
            Encoding::Cbor => {
                self.fill(4, deadline, &mut frame_start)?;
                let len = u32::from_be_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]])
                    as usize;
                if len == 0 {
                    return Err(ReadError::Malformed(Some("length 0".into())));
                }
                if len > MAX_FRAME {
                    return Err(ReadError::Malformed(None));
                }
                self.fill(4 + len, deadline, &mut frame_start)?;
                let payload: Vec<u8> = self.buf.drain(..4 + len).skip(4).collect();
                from_cbor(&payload).map_err(|d| ReadError::Malformed(Some(d.into())))
            }
            Encoding::Json => {
                let mut chunk = [0_u8; 8192];
                let mut scanned = 0;
                let end = loop {
                    if let Some(p) = self.buf[scanned..].iter().position(|&b| b == b'\n') {
                        break scanned + p;
                    }
                    scanned = self.buf.len();
                    if scanned > MAX_FRAME {
                        return Err(ReadError::Malformed(None));
                    }
                    self.read_some(&mut chunk, deadline, &mut frame_start)?;
                };
                if end > MAX_FRAME {
                    return Err(ReadError::Malformed(None));
                }
                let mut line: Vec<u8> = self.buf.drain(..=end).collect();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                if line.is_empty() {
                    return Err(ReadError::Malformed(Some("empty line".into())));
                }
                from_json(&line).map_err(|d| ReadError::Malformed(Some(d.into())))
            }
        }
    }

    /// After a failed send: read the next message the other side sent before it closed. All
    /// calls together wait at most `T_REST`.
    ///
    /// # Errors
    /// See [`ReadError`].
    pub fn read_rest(&mut self) -> Result<Value, ReadError> {
        self.end.get_or_insert_with(|| Instant::now() + T_REST);
        self.read(None)
    }

    /// After a `bye`: wait up to `T_BYE` for the other side to close, then close.
    pub fn close_after_bye(&mut self) {
        let deadline = Instant::now() + T_BYE;
        let mut chunk = [0_u8; 4096];
        loop {
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            if self.stream.set_read_timeout(Some(deadline - now)).is_err() {
                break;
            }
            match self.stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        self.stream.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(
            Address::parse("tcp:127.0.0.1:5000"),
            Ok(Address::Tcp("127.0.0.1:5000".into()))
        );
        assert_eq!(
            Address::parse("tcp:[::1]:5000"),
            Ok(Address::Tcp("[::1]:5000".into()))
        );
        assert_eq!(
            Address::parse("unix:/tmp/x"),
            Ok(Address::Unix("/tmp/x".into()))
        );
        assert_eq!(
            Address::parse("tcp:10.0.0.1:5000"),
            Err(
                "address 'tcp:10.0.0.1:5000': only loopback hosts 127.0.0.1, [::1] and localhost"
                    .into()
            )
        );
        assert_eq!(
            Address::parse("tcp:127.0.0.1"),
            Err("address 'tcp:127.0.0.1' needs a port: tcp:127.0.0.1:<port>".into())
        );
        assert_eq!(
            Address::parse("tcp:127.0.0.1:0"),
            Err("address 'tcp:127.0.0.1:0': port must be 1 to 65535".into())
        );
        assert_eq!(
            Address::parse("pipe:x"),
            Err("address 'pipe:x' must start with 'tcp:' or 'unix:'".into())
        );
        assert_eq!(
            Address::parse("unix:"),
            Err("address 'unix:' needs a path: unix:<path>".into())
        );
    }

    #[test]
    fn the_port_ends_at_65535() {
        assert_eq!(
            Address::parse("tcp:localhost:65535"),
            Ok(Address::Tcp("localhost:65535".into()))
        );
        for port in ["65536", "x", ""] {
            let a = format!("tcp:localhost:{port}");
            let want = format!("address '{a}': port must be 1 to 65535");
            assert_eq!(Address::parse(&a), Err(want), "{port}");
        }
    }

    #[test]
    fn only_the_two_encodings_are_known() {
        assert_eq!(Encoding::parse("cbor"), Some(Encoding::Cbor));
        assert_eq!(Encoding::parse("json"), Some(Encoding::Json));
        for other in ["CBOR", "jsonl", ""] {
            assert_eq!(Encoding::parse(other), None, "{other}");
        }
    }
}
