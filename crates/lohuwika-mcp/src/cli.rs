// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Command line of `lohuwika-mcp`. Exit codes: 0 done, 1 runtime error, 2 usage error.

use crate::activity::{Activity, Config as ActivityConfig};
use crate::confirm::Confirmations;
use crate::control::{self, Commands};
use crate::http;
use crate::kicad::KicadClient;
use crate::pcb_edit::{self, EditConfig};
use crate::server::{Config, Server, VERSION};
use crate::token::{self, Secret, StateDir};
use crate::tools::Levels;
use lohuwika_trace::{Trace, TraceOptions};
use std::io::{BufRead, Write};
use std::net::SocketAddrV4;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Help text.
pub const USAGE: &str = "\
lohuwika-mcp: MCP server for KiCad and LoHuWiKa

Usage:
  lohuwika-mcp serve --stdio [options]
  lohuwika-mcp serve --http 127.0.0.1:<port> [options]
  lohuwika-mcp watch [--json] [--state-dir <dir>] [--token-file <file>]
  lohuwika-mcp confirm <call id> [--state-dir <dir>]
  lohuwika-mcp pending [--state-dir <dir>]
  lohuwika-mcp --version [--json]
  lohuwika-mcp help

Options of serve:
  --allow <levels>       permission levels of the client, comma separated:
                         read, simulate, edit, git (default: read)
  --trace <dir>          record every MCP call (docs/api/trace.md); also env LOHUWIKA_TRACE
  --state-dir <dir>      folder for the token files (default: per process, user only)
  --kicad-socket <path>  KiCad API socket (default: KICAD_API_SOCKET, else search)
  --share-activity       the AI may read what happens in KiCad (activity_read); default off
  --log-activity         record KiCad activity to <project>-lohuwika/activity/<date>.jsonl
                         (local files only); default off
  --library <dir>        library of the project; create_part writes new parts into it
  --confirm on|off       edit calls wait for `lohuwika-mcp confirm <call id>` (default: on)

watch prints what happens in KiCad, one line per event (--json: the JSON lines), using
the owner token of the running server; --state-dir is needed when more than one runs.

confirm and pending talk to the running server over its control channel with the owner
token; --state-dir is needed when more than one server runs.

Environment: LOHUWIKA_BIN (path of lohuwika), KICAD_API_SOCKET, KICAD_API_TOKEN,
KICAD_CLI (path of kicad-cli), LOHUWIKA_TRACE. Spec: docs/api/mcp.md
";

/// Transport of `serve`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// MCP on standard input and output.
    Stdio,
    /// MCP over HTTP on this address.
    Http(SocketAddrV4),
}

/// Parsed `serve` options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServeOptions {
    /// Transport.
    pub mode: Mode,
    /// `--allow`.
    pub levels: Levels,
    /// `--trace`.
    pub trace: Option<PathBuf>,
    /// `--state-dir`.
    pub state_dir: Option<PathBuf>,
    /// `--kicad-socket`.
    pub kicad_socket: Option<String>,
    /// `--share-activity` (LoHuWiKa#026): the AI may read activity events. Default off.
    pub share_activity: bool,
    /// `--log-activity` (LoHuWiKa#026): write the day log. Default off.
    pub log_activity: bool,
    /// `--confirm` (LoHuWiKa#022): edit calls wait for the owner. Default on.
    pub confirm: bool,
    /// `--library` (LoHuWiKa#114): library of the project, for `create_part`.
    pub library: Option<PathBuf>,
}

/// Parse the arguments after `serve`.
///
/// # Errors
/// Usage error text.
pub fn parse_serve(args: &[String]) -> Result<ServeOptions, String> {
    let mut stdio = false;
    let mut http_addr = None;
    let mut levels = None;
    let mut trace = None;
    let mut state_dir = None;
    let mut kicad_socket = None;
    let (mut share_activity, mut log_activity) = (false, false);
    let mut confirm = true;
    let mut library = None;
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
            "--stdio" if inline.is_none() => stdio = true,
            "--share-activity" if inline.is_none() => share_activity = true,
            "--log-activity" if inline.is_none() => log_activity = true,
            "--http" => http_addr = Some(http::check_bind(&value()?)?),
            "--allow" => levels = Some(Levels::parse(&value()?)?),
            "--trace" => trace = Some(PathBuf::from(value()?)),
            "--state-dir" => state_dir = Some(PathBuf::from(value()?)),
            "--kicad-socket" => kicad_socket = Some(value()?),
            "--library" => library = Some(PathBuf::from(value()?)),
            "--confirm" => {
                confirm = match value()?.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err("--confirm must be on or off".into()),
                }
            }
            _ if a.starts_with('-') => return Err(format!("unknown option '{a}'")),
            _ => return Err(format!("unexpected argument '{a}'")),
        }
    }
    let mode = match (stdio, http_addr) {
        (true, Some(_)) => return Err("--stdio and --http cannot be combined".into()),
        (true, None) => Mode::Stdio,
        (false, Some(a)) => Mode::Http(a),
        (false, None) => return Err("serve needs --stdio or --http 127.0.0.1:<port>".into()),
    };
    Ok(ServeOptions {
        mode,
        levels: levels.unwrap_or_else(Levels::default_read),
        trace,
        state_dir,
        kicad_socket,
        share_activity,
        log_activity,
        confirm,
        library,
    })
}

fn log(line: &str) {
    let mut e = std::io::stderr().lock();
    let _ = writeln!(e, "lohuwika-mcp: {line}");
}

fn usage_error(msg: &str) -> i32 {
    log(&format!("error: {msg}"));
    2
}

/// Run the program; returns the exit code.
#[must_use]
pub fn main(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        None => {
            eprint!("{USAGE}");
            2
        }
        Some("help" | "--help" | "-h") if args.len() == 1 => {
            print!("{USAGE}");
            0
        }
        Some("--version") => match &args[1..] {
            [] => {
                println!("lohuwika-mcp {VERSION}");
                0
            }
            [j] if j == "--json" => {
                println!(
                    "{}",
                    serde_json::json!({
                        "name": "lohuwika-mcp",
                        "version": VERSION,
                        "lohuwika_api": crate::lohuwika::EXPECTED_API,
                        "kicad_supported": crate::kicad::SUPPORTED_RANGE,
                    })
                );
                0
            }
            [x, ..] => usage_error(&format!("unexpected argument '{x}'")),
        },
        Some("watch") => crate::activity::watch::main(&args[1..]),
        Some("serve") => match parse_serve(&args[1..]) {
            Ok(o) => serve(&o),
            Err(e) => usage_error(&e),
        },
        Some(c @ ("confirm" | "pending")) => owner_command(c, &args[1..]),
        Some(a) if a.starts_with('-') => usage_error(&format!("unknown option '{a}'")),
        Some(a) => usage_error(&format!("unknown command '{a}'")),
    }
}

fn open_trace(dir: Option<&PathBuf>) -> Trace {
    let env = std::env::var_os("LOHUWIKA_TRACE").filter(|v| !v.is_empty());
    let Some(dir) = dir.cloned().or_else(|| env.map(PathBuf::from)) else {
        return Trace::off();
    };
    let mut opts = TraceOptions::new("mcp");
    for w in lohuwika_trace::apply_config(&dir, &mut opts) {
        log(&format!("warning: {w}"));
    }
    match Trace::open(&dir, opts) {
        Ok(t) => {
            if let Some(f) = t.file() {
                log(&format!("trace on: {}", f.display()));
            }
            t
        }
        Err(w) => {
            log(&format!("warning: {w}"));
            Trace::off()
        }
    }
}

fn fail(state: &StateDir, msg: &str) -> i32 {
    state.cleanup();
    log(&format!("error: {msg}"));
    1
}

/// `serve`: bind, write tokens, start the control channel, run the transport.
#[must_use]
pub fn serve(o: &ServeOptions) -> i32 {
    // Bind first: a failed start leaves no token files.
    let listener = match &o.mode {
        Mode::Http(a) => match http::bind(*a) {
            Ok(l) => Some(l),
            Err(e) => {
                log(&format!("error: {e}"));
                return 1;
            }
        },
        Mode::Stdio => None,
    };
    let state = o
        .state_dir
        .clone()
        .map_or_else(token::default_state_dir, Ok)
        .and_then(StateDir::create);
    let mut state = match state {
        Ok(s) => s,
        Err(e) => {
            log(&format!("error: {e}"));
            return 1;
        }
    };
    let (session, owner) = match (Secret::random(), Secret::random()) {
        (Ok(s), Ok(w)) => (s, w),
        (Err(e), _) | (_, Err(e)) => return fail(&state, &e),
    };
    let session_file = match state.write(token::SESSION_FILE, session.expose()) {
        Ok(p) => p,
        Err(e) => return fail(&state, &e),
    };
    let owner_file = match state.write(token::OWNER_FILE, owner.expose()) {
        Ok(p) => p,
        Err(e) => return fail(&state, &e),
    };
    let kicad = KicadClient::from_env(o.kicad_socket.as_deref());
    let activity = Activity::new(ActivityConfig {
        share: o.share_activity,
        log: o.log_activity,
        kicad: kicad.clone(),
        server_log: Arc::new(log),
        interval: crate::activity::poll::INTERVAL,
    });
    let confirmations = o.confirm.then(Confirmations::new);
    let mut commands = Commands::base();
    activity.add_commands(&mut commands);
    if let Some(c) = &confirmations {
        c.add_commands(&mut commands);
    }
    let control_addr = match control::start(owner, commands) {
        Ok(a) => a,
        Err(e) => return fail(&state, &e),
    };
    if let Err(e) = state.write(token::CONTROL_FILE, &control_addr.to_string()) {
        return fail(&state, &e);
    }
    {
        let state = state.clone();
        let _ = ctrlc::set_handler(move || {
            // First the import, so that no simulation starts behind it.
            crate::leftovers::end_all();
            crate::sim::stop_all();
            state.cleanup();
            std::process::exit(130);
        });
    }
    log(&format!("lohuwika-mcp {VERSION}"));
    log(&format!("session token file: {}", session_file.display()));
    log(&format!("owner token file: {}", owner_file.display()));
    log(&format!("control channel: {control_addr}"));
    log(&format!("permission levels: {}", o.levels));
    for l in activity.start_lines() {
        log(&l);
    }
    log(&format!(
        "confirm edits: {}",
        if o.confirm { "on" } else { "off" }
    ));

    let mut cfg = Config::from_env();
    cfg.levels = o.levels.clone();
    cfg.kicad = kicad;
    cfg.trace = open_trace(o.trace.as_ref());
    cfg.log = Arc::new(log);
    let checks = crate::checks::CheckConfig::from_env(Arc::clone(&cfg.log));
    let mut server = Server::new(cfg);
    for t in activity.tools() {
        server.add_tool(t);
    }
    for t in crate::checks::tools(&checks) {
        server.add_tool(t);
    }
    for t in crate::layout::tools(&crate::layout::LayoutConfig::from_env()) {
        server.add_tool(t);
    }
    for t in pcb_edit::tools(EditConfig {
        confirm: confirmations,
        log: Arc::new(log),
    }) {
        server.add_tool(t);
    }
    for t in crate::sim::tools(&crate::sim::SimConfig::from_env()) {
        server.add_tool(t);
    }
    let render = crate::render::tools(&checks);
    for t in crate::create_part::tools(&crate::create_part::PartConfig {
        library: o.library.clone(),
        checks,
    }) {
        server.add_tool(t);
    }
    for t in render {
        server.add_tool(t);
    }
    let server = Arc::new(server);
    if o.log_activity {
        activity.ensure_polling();
    }
    log(&format!(
        "KiCad: {}",
        server.context().kicad.status().message()
    ));
    log(&format!(
        "LoHuWiKa: {}",
        server.context().lohuwika_status(true).message()
    ));

    match listener {
        Some(l) => {
            match http::local_addr(&l) {
                Ok(a) => log(&format!("listening on http://{a}/mcp")),
                Err(e) => return fail(&state, &e),
            }
            http::serve(&l, &server, &Arc::new(session));
            crate::sim::stop_all();
            state.cleanup();
            0
        }
        None => {
            let stdin = std::io::stdin();
            let mut out = std::io::stdout().lock();
            let mut input = stdin.lock();
            let mut raw = Vec::new();
            loop {
                raw.clear();
                match input.read_until(b'\n', &mut raw) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                // Bytes that are not UTF-8 give a parse error, not the end of the session.
                let line = String::from_utf8_lossy(&raw);
                if line.trim().is_empty() {
                    continue;
                }
                if let Some(answer) = server.handle(&line) {
                    if writeln!(out, "{answer}")
                        .and_then(|()| out.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            }
            crate::sim::stop_all();
            state.cleanup();
            0
        }
    }
}

/// The server of the state folder `dir` answers. A crash leaves the folder behind.
fn is_live(dir: &Path) -> bool {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    let addr = read(token::CONTROL_FILE).trim().parse();
    addr.is_ok_and(|a| control::answers(a, read(token::OWNER_FILE).trim()))
}

/// State folders of running servers: `--state-dir`, else every folder below the default
/// base whose control channel answers.
fn find_servers(state_dir: Option<PathBuf>) -> Result<Vec<PathBuf>, String> {
    if let Some(d) = state_dir {
        return Ok(vec![d]);
    }
    let base = token::default_state_dir()?;
    let base = base.parent().map(PathBuf::from).unwrap_or(base);
    let mut out: Vec<PathBuf> = std::fs::read_dir(&base)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.join(token::CONTROL_FILE).is_file() && is_live(p))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    Ok(out)
}

/// `confirm <call id>` and `pending` (LoHuWiKa#022 R4): owner commands over the control
/// channel of the running server.
fn owner_command(command: &str, args: &[String]) -> i32 {
    let mut state_dir = None;
    let mut call = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.split_once('=') {
            Some(("--state-dir", v)) => state_dir = Some(PathBuf::from(v)),
            _ if a == "--state-dir" => match it.next() {
                Some(v) => state_dir = Some(PathBuf::from(v)),
                None => return usage_error("option --state-dir needs a value"),
            },
            _ if a.starts_with('-') => return usage_error(&format!("unknown option '{a}'")),
            _ if command == "confirm" && call.is_none() => match a.parse::<u64>() {
                Ok(n) => call = Some(n),
                Err(_) => return usage_error(&format!("call id must be a number: '{a}'")),
            },
            _ => return usage_error(&format!("unexpected argument '{a}'")),
        }
    }
    if command == "confirm" && call.is_none() {
        return usage_error("confirm needs a call id: lohuwika-mcp confirm <call id>");
    }
    let dirs = match find_servers(state_dir) {
        Ok(d) => d,
        Err(e) => {
            log(&format!("error: {e}"));
            return 1;
        }
    };
    let dir = match dirs.as_slice() {
        [d] => d,
        [] => {
            log("error: no running lohuwika-mcp found: use --state-dir <dir>");
            return 1;
        }
        many => {
            let names: Vec<String> = many.iter().map(|d| d.display().to_string()).collect();
            log(&format!(
                "error: more than one lohuwika-mcp runs ({}): use --state-dir <dir>",
                names.join(", ")
            ));
            return 1;
        }
    };
    let read = |name: &str| {
        std::fs::read_to_string(dir.join(name))
            .map(|t| t.trim().to_owned())
            .map_err(|e| format!("cannot read {}: {e}", dir.join(name).display()))
    };
    let result = read(token::CONTROL_FILE).and_then(|addr| {
        let addr: std::net::SocketAddr = addr
            .parse()
            .map_err(|_| format!("bad control address in {}", dir.display()))?;
        let owner = read(token::OWNER_FILE)?;
        let args = match call {
            Some(c) => serde_json::json!({"call": c}),
            None => serde_json::json!({}),
        };
        control::request(addr, &owner, command, &args)
    });
    match result {
        Ok(a) if a["ok"] == true => {
            match command {
                "confirm" => println!("call {} confirmed", call.unwrap_or_default()),
                _ => println!("{}", a["result"]),
            }
            0
        }
        Ok(a) => {
            log(&format!(
                "error: {}",
                a["error"].as_str().unwrap_or("unknown error")
            ));
            1
        }
        Err(e) => {
            log(&format!("error: {e}"));
            1
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn p(a: &[&str]) -> Result<ServeOptions, String> {
        parse_serve(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    }

    #[test]
    fn serve_options() {
        let o = p(&["--stdio", "--allow", "read,simulate", "--trace=t"]).unwrap();
        assert_eq!(o.mode, Mode::Stdio);
        assert_eq!(o.levels.to_string(), "read,simulate");
        assert_eq!(o.trace, Some(PathBuf::from("t")));
        assert!(
            !o.share_activity && !o.log_activity,
            "activity is off by default"
        );
        let o = p(&["--stdio", "--share-activity", "--log-activity"]).unwrap();
        assert!(o.share_activity && o.log_activity);
        assert_eq!(
            p(&["--stdio", "--share-activity=yes"]).unwrap_err(),
            "unknown option '--share-activity=yes'"
        );
        assert!(o.confirm, "confirmation is on by default");
        assert!(!p(&["--stdio", "--confirm=off"]).unwrap().confirm);
        assert!(p(&["--stdio", "--confirm", "on"]).unwrap().confirm);
        let o = p(&["--http", "127.0.0.1:0"]).unwrap();
        assert_eq!(o.levels.to_string(), "read");
        assert!(matches!(o.mode, Mode::Http(_)));
    }

    #[test]
    fn serve_usage_errors() {
        assert_eq!(
            p(&[]).unwrap_err(),
            "serve needs --stdio or --http 127.0.0.1:<port>"
        );
        assert_eq!(
            p(&["--stdio", "--http", "127.0.0.1:1"]).unwrap_err(),
            "--stdio and --http cannot be combined"
        );
        assert_eq!(p(&["--allow"]).unwrap_err(), "option --allow needs a value");
        assert_eq!(p(&["--x"]).unwrap_err(), "unknown option '--x'");
        assert_eq!(
            p(&["--stdio", "--confirm", "maybe"]).unwrap_err(),
            "--confirm must be on or off"
        );
        assert_eq!(p(&["x"]).unwrap_err(), "unexpected argument 'x'");
        assert_eq!(p(&["--stdio=1"]).unwrap_err(), "unknown option '--stdio=1'");
        assert_eq!(
            p(&["--http", "0.0.0.0:7000"]).unwrap_err(),
            "refusing to bind 0.0.0.0: only 127.0.0.1 is allowed"
        );
    }

    #[test]
    fn folders_and_the_socket_are_taken_as_given() {
        let o = p(&[
            "--stdio",
            "--library",
            "lib",
            "--state-dir=st",
            "--kicad-socket",
            "s",
        ])
        .unwrap();
        assert_eq!(o.library, Some(PathBuf::from("lib")));
        assert_eq!(o.state_dir, Some(PathBuf::from("st")));
        assert_eq!(o.kicad_socket.as_deref(), Some("s"));
        assert_eq!(
            p(&["--stdio", "--library"]).unwrap_err(),
            "option --library needs a value"
        );
    }

    #[test]
    fn owner_commands_tell_usage_errors_from_a_missing_server() {
        let run = |a: &[&str]| main(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        for usage in [
            &["confirm"][..],
            &["confirm", "1", "2"],
            &["pending", "1"],
            &["pending", "--state-dir"],
            &["pending", "--x"],
        ] {
            assert_eq!(run(usage), 2, "{usage:?}");
        }
        assert_eq!(run(&["pending", "--state-dir", "no-such-dir"]), 1);
        assert_eq!(run(&["confirm", "1", "--state-dir=no-such-dir"]), 1);
    }

    #[test]
    fn the_program_needs_a_known_command() {
        let run = |a: &[&str]| main(&a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
        assert_eq!(run(&["help"]), 0);
        for bad in [
            &[][..],
            &["help", "x"],
            &["--version", "x"],
            &["--nope"],
            &["nope"],
        ] {
            assert_eq!(run(bad), 2, "{bad:?}");
        }
    }
}
