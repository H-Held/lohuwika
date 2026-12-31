// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Route state file `<out>.route-state` (R5): everything the negotiation needs to continue
//! exactly where it stopped.
//!
//! Format: line `LOHUWIKA-ROUTE-STATE 1`, one JSON line, then the history as little-endian
//! `f32` values (route layer * cells).

use std::path::Path;

use serde_json::{json, Value};

use crate::router::{Best, Negotiation, Path as RPath, RoutedNet};
use crate::RouteError;

const MAGIC: &str = "LOHUWIKA-ROUTE-STATE 1\n";

fn routes_json(r: &[RoutedNet]) -> Value {
    Value::Array(
        r.iter()
            .map(|n| {
                json!({
                    "paths": n.paths.iter().map(|p| json!({"s": p.states, "z": p.zone_end})).collect::<Vec<_>>(),
                    "unreachable": n.unreachable,
                })
            })
            .collect(),
    )
}

fn routes_from(v: &Value) -> Option<Vec<RoutedNet>> {
    v.as_array()?
        .iter()
        .map(|n| {
            let paths = n
                .get("paths")?
                .as_array()?
                .iter()
                .map(|p| {
                    let states = p
                        .get("s")?
                        .as_array()?
                        .iter()
                        .map(|x| x.as_u64().and_then(|x| u32::try_from(x).ok()))
                        .collect::<Option<Vec<u32>>>()?;
                    Some(RPath {
                        states,
                        zone_end: p.get("z")?.as_bool()?,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let unreachable = n
                .get("unreachable")?
                .as_array()?
                .iter()
                .map(|x| x.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()?;
            Some(RoutedNet { paths, unreachable })
        })
        .collect()
}

/// Bytes of a state file.
pub fn encode(board_sha256: &str, fingerprint: &str, neg: &Negotiation) -> Vec<u8> {
    let head = json!({
        "board_sha256": board_sha256,
        "fingerprint": fingerprint,
        "pass": neg.pass,
        "pres_bits": neg.pres.to_bits(),
        "done": neg.done,
        "to_route": neg.to_route,
        "routes": routes_json(&neg.routes),
        "best": neg.best.as_ref().map(|b| json!({
            "nets": b.key.0, "cells": b.key.1, "pass": b.pass, "routes": routes_json(&b.routes)
        })),
        "hist_len": neg.hist.len(),
    });
    let mut out = MAGIC.as_bytes().to_vec();
    out.extend_from_slice(head.to_string().as_bytes());
    out.push(b'\n');
    for h in &neg.hist {
        out.extend_from_slice(&h.to_le_bytes());
    }
    out
}

/// Write a state file (via a temporary file, so a crash leaves the old one).
pub fn save(path: &Path, bytes: &[u8]) -> Result<(), RouteError> {
    let tmp = path.with_extension("route-state.tmp");
    let fail = |e: std::io::Error| {
        RouteError::input("E1366", format!("cannot write '{}': {e}", path.display()))
    };
    std::fs::write(&tmp, bytes).map_err(fail)?;
    std::fs::rename(&tmp, path).map_err(fail)
}

/// Read a state file; checks the board hash (E1362) and the options (E1368).
pub fn load(path: &Path, board_sha256: &str, fingerprint: &str) -> Result<Negotiation, RouteError> {
    let bad = |why: &str| {
        RouteError::input(
            "E1368",
            format!("cannot use route state '{}': {why}", path.display()),
        )
    };
    let bytes = std::fs::read(path).map_err(|e| bad(&e.to_string()))?;
    let rest = bytes
        .strip_prefix(MAGIC.as_bytes())
        .ok_or_else(|| bad("not a route state file"))?;
    let nl = rest
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| bad("file is cut off"))?;
    let head: Value = serde_json::from_slice(&rest[..nl]).map_err(|e| bad(&e.to_string()))?;
    if head.get("board_sha256").and_then(Value::as_str) != Some(board_sha256) {
        return Err(RouteError::input(
            "E1362",
            "route state belongs to another board (hash mismatch)".to_owned(),
        ));
    }
    if head.get("fingerprint").and_then(Value::as_str) != Some(fingerprint) {
        return Err(bad(
            "made with other options (grid, nets, layers or rules differ)",
        ));
    }
    let blob = &rest[nl + 1..];
    let hist_len = head
        .get("hist_len")
        .and_then(Value::as_u64)
        .ok_or_else(|| bad("file is damaged"))? as usize;
    if blob.len() != hist_len * 4 {
        return Err(bad("file is cut off"));
    }
    let hist = blob
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let damaged = || bad("file is damaged");
    let num = |k: &str| head.get(k).and_then(Value::as_u64).ok_or_else(damaged);
    let best = match head.get("best") {
        Some(Value::Null) | None => None,
        Some(b) => Some(Best {
            key: (
                b.get("nets").and_then(Value::as_u64).ok_or_else(damaged)? as usize,
                b.get("cells").and_then(Value::as_u64).ok_or_else(damaged)? as usize,
            ),
            pass: b.get("pass").and_then(Value::as_u64).ok_or_else(damaged)? as usize,
            routes: b.get("routes").and_then(routes_from).ok_or_else(damaged)?,
        }),
    };
    Ok(Negotiation {
        pass: num("pass")? as usize,
        pres: f32::from_bits(u32::try_from(num("pres_bits")?).map_err(|_| damaged())?),
        hist,
        routes: head
            .get("routes")
            .and_then(routes_from)
            .ok_or_else(damaged)?,
        to_route: head
            .get("to_route")
            .and_then(Value::as_array)
            .and_then(|a| a.iter().map(|x| x.as_u64().map(|x| x as usize)).collect())
            .ok_or_else(damaged)?,
        best,
        done: head
            .get("done")
            .and_then(Value::as_bool)
            .ok_or_else(damaged)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Negotiation {
        let routes = vec![RoutedNet {
            paths: vec![RPath {
                states: vec![1, 2, u32::MAX],
                zone_end: true,
            }],
            unreachable: vec!["R1.1".to_owned()],
        }];
        Negotiation {
            pass: 3,
            pres: 1.5,
            hist: vec![0.0, 0.6, -2.5],
            routes: routes.clone(),
            to_route: vec![0],
            best: Some(Best {
                key: (2, 9),
                pass: 2,
                routes,
            }),
            done: false,
        }
    }

    /// Load `bytes` as the state of board "b" with options "f".
    fn load_bytes(name: &str, bytes: &[u8]) -> (String, Result<Negotiation, RouteError>) {
        let file = std::env::temp_dir().join(format!(
            "lohuwika-route-state-{}-{name}",
            std::process::id()
        ));
        std::fs::write(&file, bytes).expect("write state");
        let r = load(&file, "b", "f");
        let _ = std::fs::remove_file(&file);
        (file.display().to_string(), r)
    }

    #[test]
    fn a_state_reads_back_as_it_was_written() {
        let (_, r) = load_bytes("round", &encode("b", "f", &sample()));
        assert_eq!(r.expect("load"), sample());
    }

    #[test]
    fn a_broken_state_file_says_what_is_wrong() {
        let good = encode("b", "f", &sample());
        let head = |json: &str| format!("{MAGIC}{json}\n").into_bytes();
        let ids = "\"board_sha256\":\"b\",\"fingerprint\":\"f\"";
        for (name, bytes, why) in [
            (
                "magic",
                b"LOHUWIKA-ROUTE-STATE 2\n".to_vec(),
                "not a route state file",
            ),
            (
                "line",
                format!("{MAGIC}{{}}").into_bytes(),
                "file is cut off",
            ),
            // One byte of the three history values is missing.
            ("blob", good[..good.len() - 1].to_vec(), "file is cut off"),
            ("len", head(&format!("{{{ids}}}")), "file is damaged"),
            (
                "fields",
                head(&format!("{{{ids},\"hist_len\":0}}")),
                "file is damaged",
            ),
        ] {
            let (file, r) = load_bytes(name, &bytes);
            let e = r.expect_err(name);
            assert_eq!(
                (e.code, e.message),
                ("E1368", format!("cannot use route state '{file}': {why}")),
                "{name}"
            );
        }
    }

    #[test]
    fn a_state_number_over_32_bit_is_refused() {
        let route = |s: u64| json!([{"paths": [{"s": [s], "z": false}], "unreachable": []}]);
        let max = u64::from(u32::MAX);
        assert_eq!(
            routes_from(&route(max)).expect("fits")[0].paths[0].states,
            [u32::MAX]
        );
        assert_eq!(routes_from(&route(max + 1)), None);
    }
}
