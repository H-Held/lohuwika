// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! NNG REP server over a Unix socket for the fake KiCads, written independently of the
//! crate's client code (`src/nng.rs`). One request per connection, one after the other.

use lohuwika_mcp::proto::{self, Writer};
use std::io::{Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the fake does with a request.
pub enum Answer {
    /// Send this `ApiResponse`.
    Reply(Vec<u8>),
    /// Say nothing for 5 s, then close the connection.
    Hang,
    /// Close the connection and stop listening.
    Die,
}

/// Serve `dir/api.sock`; `answer` gets every raw `ApiRequest`. Returns the socket path.
pub fn serve(dir: &Path, mut answer: impl FnMut(&[u8]) -> Answer + Send + 'static) -> PathBuf {
    let path = dir.join("api.sock");
    let _ = std::fs::remove_file(&path);
    let l = UnixListener::bind(&path).unwrap();
    let socket = path.clone();
    std::thread::spawn(move || {
        // TC-024-2: on `Die` the socket is gone before the client sees the connection
        // close; else its next request could still reach the dying listener.
        let mut dying = None;
        for s in l.incoming() {
            let Ok(mut s) = s else { break };
            let mut hs = [0u8; 8];
            if s.read_exact(&mut hs).is_err() {
                continue;
            }
            assert_eq!(hs, [0, b'S', b'P', 0, 0, 0x30, 0, 0], "REQ0 handshake");
            s.write_all(&[0, b'S', b'P', 0, 0, 0x31, 0, 0]).unwrap();
            let mut head = [0u8; 9];
            if s.read_exact(&mut head).is_err() {
                continue;
            }
            assert_eq!(head[0], 1);
            let len = u64::from_be_bytes(head[1..].try_into().unwrap()) as usize;
            let mut payload = vec![0u8; len];
            s.read_exact(&mut payload).unwrap();
            let (id, body) = payload.split_at(4);
            assert_eq!(id[0] & 0x80, 0x80, "request id has the high bit");
            match answer(body) {
                Answer::Reply(r) => {
                    let mut out = vec![1u8];
                    out.extend_from_slice(&((r.len() + 4) as u64).to_be_bytes());
                    out.extend_from_slice(id);
                    out.extend_from_slice(&r);
                    let _ = s.write_all(&out);
                }
                Answer::Hang => std::thread::sleep(Duration::from_secs(5)),
                Answer::Die => {
                    let _ = std::fs::remove_file(&socket);
                    dying = Some(s);
                    break;
                }
            }
        }
        drop(l);
        drop(dying);
    });
    path
}

/// Type name and inner message of an `ApiRequest`.
pub fn inner(req: &[u8]) -> (String, Vec<u8>) {
    let f = proto::fields(req).unwrap();
    let any = proto::fields(proto::get_bytes(&f, 2).unwrap().unwrap()).unwrap();
    let url = proto::get_string(&any, 1).unwrap();
    let value = proto::get_bytes(&any, 2)
        .unwrap()
        .unwrap_or_default()
        .to_vec();
    (url.rsplit('/').next().unwrap().to_owned(), value)
}

/// `ApiResponse` with a status and an inner message.
pub fn reply(status: u64, message: &str, inner_type: &str, value: &[u8]) -> Vec<u8> {
    let mut st = Writer::new();
    st.uint(1, status);
    st.string(2, message);
    let mut any = Writer::new();
    any.string(1, &format!("type.googleapis.com/{inner_type}"));
    any.bytes(2, value);
    let mut w = Writer::new();
    w.message(1, &Writer::new());
    w.message(2, &st);
    w.message(3, &any);
    w.into_bytes()
}
