// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Manual check against a running KiCad 10 with the API switched on (LoHuWiKa#021):
//! `cargo test -p lohuwika-mcp --test real_kicad -- --ignored --nocapture`.
//! With env `LOHUWIKA_MCP_RECORD=<file>` the raw answers are written in the format of
//! `tests/fixtures/kicad-10.0.8-session.txt`, to replace the protoc-made fixture.
#![allow(clippy::unwrap_used)]

use lohuwika_mcp::kicad::{self, Edition, KicadClient, KicadStatus};
use lohuwika_mcp::nng;
use std::fmt::Write as _;

#[test]
#[ignore = "needs a running KiCad 10 with the IPC API on"]
fn real_kicad_session() {
    let c = KicadClient::from_env(None);
    let status = c.status();
    println!("KiCad: {}", status.message());
    let KicadStatus::Ok { version, edition } = &status else {
        panic!("no supported KiCad: {}", status.message());
    };
    assert_eq!(version.major, kicad::SUPPORTED_MAJOR);
    println!("features: {:?}", status.features());
    if let Edition::Unknown(why) = edition {
        panic!("fork check failed: {why}");
    }
    let Some(file) = std::env::var_os("LOHUWIKA_MCP_RECORD") else {
        return;
    };
    let mut out = String::from(
        "# KiCad IPC messages, recorded from a running KiCad (real_kicad.rs).\n\
         # <name> <hex of the ApiRequest or ApiResponse>\n",
    );
    for (name, ty) in [
        ("ping_ok", "kiapi.common.commands.Ping"),
        ("version", "kiapi.common.commands.GetVersion"),
        ("fork_info", kicad::FORK_INFO_REQUEST),
    ] {
        let body = kicad::encode_request(&c.token, "lohuwika-mcp-record", ty, &[]);
        let path = c
            .candidates()
            .into_iter()
            .find(|p| nng::call(p, &body, c.timeout).is_ok())
            .unwrap();
        let reply = nng::call(&path, &body, c.timeout).unwrap();
        let hex: String = reply.iter().fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        });
        let _ = writeln!(out, "{name} {hex}");
    }
    std::fs::write(file, out).unwrap();
}

/// LoHuWiKa#026 C3, C4, C13 by hand: open a board, run this, then within 20 s select a
/// footprint and drag it. Prints every event line with its time after the change.
#[test]
#[ignore = "needs a running KiCad 10 with a board open and a person at the mouse"]
fn real_kicad_activity_polling() {
    use lohuwika_mcp::activity::event::line;
    use lohuwika_mcp::activity::kicad_pcb::KicadPcb;
    use lohuwika_mcp::activity::poll::{self, Source};
    use std::time::{Duration, Instant};
    let mut src = KicadPcb::new(KicadClient::from_env(None));
    let mut last = src.snapshot().expect("board snapshot");
    println!(
        "board {}: {} items, {} selected; select and drag a footprint now",
        last.board,
        last.items.len(),
        last.selection.len()
    );
    let end = Instant::now() + Duration::from_secs(20);
    let mut kinds = Vec::new();
    while Instant::now() < end {
        std::thread::sleep(poll::INTERVAL);
        let Ok(s) = src.snapshot() else { continue };
        let t = lohuwika_trace::time::format_utc_ms(lohuwika_trace::time::now_ms());
        for e in poll::diff(&last, &s, &t) {
            println!("{}", line(&e));
            kinds.push(e["kind"].as_str().unwrap_or("").to_owned());
        }
        last = s;
    }
    assert!(kinds.iter().any(|k| k == "select"), "no select event");
    assert!(kinds.iter().any(|k| k == "move"), "no move event");
}
