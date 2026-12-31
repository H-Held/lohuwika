// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika-mcp watch` (LoHuWiKa#026 R2, R3): prints the activity stream of a running
//! server, one readable line per event (or the JSON lines with `--json`). Uses the control
//! channel with the owner token; without it the server answers `wrong token` and sends no
//! event. Exit codes: 0 stream ended (`KiCad closed; event stream ended`), 1 error, 2 usage.

use super::event;
use crate::token;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

/// Parsed options of `watch`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WatchOptions {
    /// `--json`: print the JSON lines unchanged.
    pub json: bool,
    /// `--state-dir`: folder of the running server.
    pub state_dir: Option<PathBuf>,
    /// `--token-file`: owner token file (default `<state>/owner-token`).
    pub token_file: Option<PathBuf>,
}

/// Parse the arguments after `watch`.
///
/// # Errors
/// Usage error text.
pub fn parse(args: &[String]) -> Result<WatchOptions, String> {
    let mut o = WatchOptions::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_owned())),
            _ => (a.as_str(), None),
        };
        let mut value = || {
            inline
                .clone()
                .or_else(|| it.next().cloned())
                .ok_or_else(|| format!("option {name} needs a value"))
        };
        match name {
            "--json" if inline.is_none() => o.json = true,
            "--state-dir" => o.state_dir = Some(PathBuf::from(value()?)),
            "--token-file" => o.token_file = Some(PathBuf::from(value()?)),
            _ if a.starts_with('-') => return Err(format!("unknown option '{a}'")),
            _ => return Err(format!("unexpected argument '{a}'")),
        }
    }
    Ok(o)
}

fn log(line: &str) {
    let mut e = std::io::stderr().lock();
    let _ = writeln!(e, "lohuwika-mcp: {line}");
}

/// State folders of running servers: `--state-dir`, else every folder below the default
/// base that has a control address.
///
/// # Errors
/// No default folder.
pub fn find_servers(state_dir: Option<&PathBuf>) -> Result<Vec<PathBuf>, String> {
    if let Some(d) = state_dir {
        return Ok(vec![d.clone()]);
    }
    let base = token::default_state_dir()?;
    let base = base.parent().map(PathBuf::from).unwrap_or(base);
    let mut out: Vec<PathBuf> = std::fs::read_dir(&base)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.join(token::CONTROL_FILE).is_file())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    Ok(out)
}

fn connect(o: &WatchOptions) -> Result<TcpStream, String> {
    let dirs = find_servers(o.state_dir.as_ref())?;
    let dir = match dirs.as_slice() {
        [d] => d,
        [] => return Err("no running lohuwika-mcp found: use --state-dir <dir>".into()),
        many => {
            let names: Vec<String> = many.iter().map(|d| d.display().to_string()).collect();
            return Err(format!(
                "more than one lohuwika-mcp runs ({}): use --state-dir <dir>",
                names.join(", ")
            ));
        }
    };
    let read = |p: PathBuf| {
        std::fs::read_to_string(&p)
            .map(|t| t.trim().to_owned())
            .map_err(|e| format!("cannot read {}: {e}", p.display()))
    };
    let addr: SocketAddr = read(dir.join(token::CONTROL_FILE))?
        .parse()
        .map_err(|_| format!("bad control address in {}", dir.display()))?;
    let token = read(
        o.token_file
            .clone()
            .unwrap_or_else(|| dir.join(token::OWNER_FILE)),
    )?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .map_err(|e| format!("cannot reach control channel {addr}: {e}"))?;
    let req = json!({"token": token, "command": "watch", "args": {}});
    writeln!(s, "{req}").map_err(|e| format!("cannot reach control channel {addr}: {e}"))?;
    Ok(s)
}

/// Run `watch`; returns the exit code.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(e) => {
            log(&format!("error: {e}"));
            return 2;
        }
    };
    let s = match connect(&o) {
        Ok(s) => s,
        Err(e) => {
            log(&format!("error: {e}"));
            return 1;
        }
    };
    let mut lines = BufReader::new(s).lines();
    let lost = || {
        log("error: connection to lohuwika-mcp lost");
        1
    };
    let first: Value = match lines.next() {
        Some(Ok(l)) => serde_json::from_str(&l).unwrap_or(Value::Null),
        _ => return lost(),
    };
    if first["ok"] != true {
        log(&format!(
            "error: {}",
            first["error"].as_str().unwrap_or("bad answer")
        ));
        return 1;
    }
    log(&format!(
        "watching KiCad ({}); events: {}",
        first["result"]["kicad"].as_str().unwrap_or("?"),
        first["result"]["events"].as_str().unwrap_or("?")
    ));
    let mut out = std::io::stdout().lock();
    for l in lines {
        let Ok(l) = l else { return lost() };
        let v: Value = serde_json::from_str(&l).unwrap_or(Value::Null);
        if let Some(e) = v.get("event") {
            let text = if o.json {
                e.to_string()
            } else {
                event::line(e)
            };
            if writeln!(out, "{text}").and_then(|()| out.flush()).is_err() {
                return 0; // stdout closed (for example `| head`)
            }
        } else if let Some(t) = v.get("end").and_then(Value::as_str) {
            log(t);
            return 0;
        }
    }
    lost()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<WatchOptions, String> {
        parse(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn options() {
        assert_eq!(p(&[]).unwrap(), WatchOptions::default());
        let o = p(&["--json", "--state-dir=s", "--token-file", "t"]).unwrap();
        assert!(o.json);
        assert_eq!(o.state_dir, Some(PathBuf::from("s")));
        assert_eq!(o.token_file, Some(PathBuf::from("t")));
        assert_eq!(p(&["--json=1"]).unwrap_err(), "unknown option '--json=1'");
        assert_eq!(
            p(&["--state-dir"]).unwrap_err(),
            "option --state-dir needs a value"
        );
        assert_eq!(p(&["x"]).unwrap_err(), "unexpected argument 'x'");
    }

    #[test]
    fn a_given_state_folder_is_the_only_server() {
        let d = PathBuf::from("some-dir");
        assert_eq!(find_servers(Some(&d)), Ok(vec![d.clone()]));
    }

    #[test]
    fn a_bad_control_address_names_the_folder() {
        let d = crate::checks::TempDir::create(&std::env::temp_dir(), "watch").unwrap();
        std::fs::write(d.0.join(token::CONTROL_FILE), "nonsense").unwrap();
        let o = WatchOptions {
            state_dir: Some(d.0.clone()),
            ..WatchOptions::default()
        };
        assert_eq!(
            connect(&o).err(),
            Some(format!("bad control address in {}", d.0.display()))
        );
    }

    #[test]
    fn a_usage_error_ends_with_2_and_a_dead_folder_with_1() {
        assert_eq!(main(&["--nope".to_owned()]), 2);
        assert_eq!(main(&["--state-dir=no-such-dir".to_owned()]), 1);
    }
}
