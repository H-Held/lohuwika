// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika session` (LoHuWiKa#074): one circuit that runs on request and whose values change on
//! the way. JSON-RPC 2.0, one message per line; format: `docs/api/session.md`.
//!
//! The run borrows its circuit. A new value therefore ends the run and starts another one from its
//! snapshot, see [`run`].

use std::collections::VecDeque;
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use lohuwika_core::sim::circuit::{SimResult, Snapshot, Transient};
use lohuwika_core::version::{check_compat, VersionInfo, API_VERSION, RPC_INCOMPATIBLE};
use lohuwika_spice::expr::parse_spice_number;
use lohuwika_spice::import::{ImportOptions, Param, Simulation};
use lohuwika_spice::netlist::FlatNetlist;
use serde_json::{json, Map, Value};

use crate::{boards, parts_cmd, usage_error, EXIT_OK};

/// Shortest time between two `progress` messages.
const PROGRESS: Duration = Duration::from_millis(100);
/// After the end of the input the requests before it get this long.
const LAST_REQUESTS: Duration = Duration::from_millis(700);
/// Then a request that cannot be interrupted (`load`) ends with the process.
const LATEST_END: Duration = Duration::from_millis(850);
/// End time of the run in s: the one of `.tran` is no limit here.
const FOREVER: f64 = 1e9;

/// JSON-RPC error: code and message.
type Failure = (i32, String);
type Answer = Result<Value, Failure>;

const NO_NETLIST: i32 = -32001;
const NO_PARAMETER: i32 = -32002;
const BAD_VALUE: i32 = -32003;
const NO_SNAPSHOT: i32 = -32004;
const NO_SIGNAL: i32 = -32005;
const NOT_LOADED: i32 = -32006;
const ENGINE: i32 = -32007;
const PARSE: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const NO_METHOD: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;

const METHODS: [&str; 7] = [
    "load",
    "advance",
    "set_param",
    "get",
    "snapshot",
    "restore",
    "stop",
];

/// A request that passed the checks every request gets.
struct Request {
    /// `None`: a notification, nobody waits for an answer.
    id: Option<Value>,
    method: String,
    params: Map<String, Value>,
}

/// `lohuwika session`.
pub(crate) fn session_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if let Some(a) = args.first() {
        let what = if a.starts_with('-') {
            "unknown option"
        } else {
            "unexpected argument"
        };
        return usage_error(err, &format!("{what} '{a}'"));
    }
    let over = Arc::new(AtomicBool::new(false));
    let ended = Arc::new(OnceLock::new());
    let lines = read_stdin(over.clone(), ended.clone());
    serve(&mut Peer::new(lines, ended, out));
    over.store(true, Ordering::SeqCst);
    EXIT_OK
}

/// The lines of the standard input. `over`: the session ended by itself. `ended`: when the input did.
fn read_stdin(over: Arc<AtomicBool>, ended: Arc<OnceLock<Instant>>) -> Receiver<Vec<u8>> {
    let (send, lines) = channel();
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        loop {
            let mut line = Vec::new();
            match input.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if send.send(line).is_err() => return,
                Ok(_) => {}
            }
        }
        ended.get_or_init(Instant::now);
        drop(send);
        std::thread::sleep(LATEST_END);
        if !over.load(Ordering::SeqCst) {
            std::process::exit(EXIT_OK);
        }
    });
    lines
}

/// The program at the other end.
struct Peer<'a> {
    lines: Receiver<Vec<u8>>,
    /// Requests that came while another one ran.
    waiting: VecDeque<Result<Request, (Option<Value>, Failure)>>,
    /// When the input ended.
    ended: Arc<OnceLock<Instant>>,
    out: &'a mut dyn Write,
    /// Nobody reads the output any more.
    deaf: bool,
}

impl<'a> Peer<'a> {
    fn new(
        lines: Receiver<Vec<u8>>,
        ended: Arc<OnceLock<Instant>>,
        out: &'a mut dyn Write,
    ) -> Self {
        Self {
            lines,
            waiting: VecDeque::new(),
            ended,
            out,
            deaf: false,
        }
    }

    fn take(&mut self, line: &[u8]) {
        if !line.trim_ascii().is_empty() {
            self.waiting.push_back(parse(line));
        }
    }

    fn late(&self) -> bool {
        self.deaf
            || self
                .ended
                .get()
                .is_some_and(|end| end.elapsed() >= LAST_REQUESTS)
    }

    /// The next request; the ones that need no circuit are answered here. `None`: the session ends.
    fn next(&mut self) -> Option<Request> {
        loop {
            if self.late() {
                return None;
            }
            let Some(request) = self.waiting.pop_front() else {
                match self.lines.recv() {
                    Ok(line) => self.take(&line),
                    Err(_) => return None,
                }
                continue;
            };
            match request {
                Err((id, failure)) => self.answer(id, Err(failure)),
                Ok(r) if matches!(&r.method[..], "hello" | "lohuwika.version") => {
                    let v = VersionInfo::current();
                    let version = json!({
                        "name": v.name,
                        "version": v.version,
                        "api": v.api,
                        "protocol": v.protocol,
                        "library_format": v.library_format,
                    });
                    self.answer(r.id, only(&r.params, &[]).map(|()| version));
                }
                Ok(r) if METHODS.contains(&&r.method[..]) => return Some(r),
                Ok(r) => {
                    let text = format!("Method not found: {}", r.method);
                    self.answer(r.id, Err((NO_METHOD, text)));
                }
            }
        }
    }

    /// Whether a running `advance` goes on: not after `stop`, the end of the input or of the reader.
    fn go_on(&mut self) -> bool {
        while let Ok(line) = self.lines.try_recv() {
            self.take(&line);
        }
        let stop = |r: &Result<Request, _>| matches!(r, Ok(r) if r.method == "stop" && r.params.is_empty());
        !self.late() && !self.waiting.iter().any(stop)
    }

    fn send(&mut self, message: &Value) {
        let sent = writeln!(self.out, "{message}").and_then(|()| self.out.flush());
        self.deaf |= sent.is_err();
    }

    fn answer(&mut self, id: Option<Value>, answer: Answer) {
        let Some(id) = id else { return };
        let mut message = json!({"jsonrpc": "2.0", "id": id, "lohuwika_api": API_VERSION});
        match answer {
            Ok(result) => message["result"] = result,
            Err((code, text)) => message["error"] = json!({"code": code, "message": text}),
        }
        self.send(&message);
    }
}

/// The request in `line`, or the id and the error of its answer. No id: a notification, no answer.
fn parse(line: &[u8]) -> Result<Request, (Option<Value>, Failure)> {
    let message: Value = serde_json::from_slice(line)
        .map_err(|e| (Some(Value::Null), (PARSE, format!("Parse error: {e}"))))?;
    let id = message.get("id").cloned();
    let known = id.clone().filter(|i| i.is_string() || i.is_number());
    // What is no request at all is answered with the id `null`.
    let invalid = |why: &str| {
        let failure = (INVALID_REQUEST, format!("Invalid Request: {why}"));
        (Some(known.clone().unwrap_or_default()), failure)
    };
    if !message.is_object() {
        return Err(invalid("one JSON object per line"));
    }
    if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Err(invalid("\"jsonrpc\" must be \"2.0\""));
    }
    if id.is_some() && known.is_none() {
        return Err(invalid("\"id\" must be a string or a number"));
    }
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return Err(invalid("\"method\" must be a string"));
    };
    if let Some(expect) = message.get("expect_api") {
        let text = |v: Option<&Value>, default: &str| {
            v.map_or_else(
                || default.to_owned(),
                |v| v.as_str().map_or_else(|| v.to_string(), str::to_owned),
            )
        };
        let client = message.get("client");
        let name = text(client.and_then(|c| c.get("name")), "client");
        let version = text(client.and_then(|c| c.get("version")), "0.0.0");
        check_compat(&name, &version, &text(Some(expect), ""))
            .map_err(|e| (id.clone(), (RPC_INCOMPATIBLE, e.to_string())))?;
    }
    let params = match message.get("params") {
        None => Map::new(),
        Some(Value::Object(p)) => p.clone(),
        Some(_) => {
            let text = "\"params\" must be an object".to_owned();
            return Err((id, (INVALID_PARAMS, text)));
        }
    };
    Ok(Request {
        id,
        method: method.to_owned(),
        params,
    })
}

/// `params` has no other keys than `keys`.
fn only(params: &Map<String, Value>, keys: &[&str]) -> Result<(), Failure> {
    match params.keys().find(|k| !keys.contains(&&k[..])) {
        Some(k) => Err((INVALID_PARAMS, format!("unknown key \"{k}\" in \"params\""))),
        None => Ok(()),
    }
}

fn needs(key: &str, what: &str) -> Failure {
    (INVALID_PARAMS, format!("\"{key}\" must be {what}"))
}

fn text<'a>(params: &'a Map<String, Value>, key: &str) -> Result<&'a str, Failure> {
    let v = params.get(key).and_then(Value::as_str);
    v.ok_or_else(|| needs(key, "a string"))
}

/// A list of strings; `None` without the key.
fn list(params: &Map<String, Value>, key: &str) -> Result<Option<Vec<String>>, Failure> {
    let Some(v) = params.get(key) else {
        return Ok(None);
    };
    let texts = v.as_array().and_then(|a| {
        a.iter()
            .map(|t| t.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
    });
    texts
        .map(Some)
        .ok_or_else(|| needs(key, "a list of strings"))
}

/// A JSON number, or a text with a number as in a netlist (`"4k7"` is none, `"4.7k"` is).
fn number(params: &Map<String, Value>, key: &str) -> Result<f64, Failure> {
    let v = match params.get(key) {
        Some(Value::String(s)) => parse_spice_number(s),
        Some(v) => v.as_f64(),
        None => None,
    };
    v.filter(|v| v.is_finite())
        .ok_or_else(|| needs(key, "a number, or a text such as \"4.7k\""))
}

/// A netlist and how its results are named.
struct Loaded {
    flat: FlatNetlist,
    sim: Simulation,
    /// Name of every result column, and its place in the nets, then the currents, of the solver.
    columns: Vec<(String, usize)>,
}

fn load(params: &Map<String, Value>) -> Result<Loaded, Failure> {
    only(params, &["netlist", "library"])?;
    let netlist = text(params, "netlist")?;
    let libraries = list(params, "library")?.unwrap_or_default();
    let refused = |why: &str| (NOT_LOADED, format!("E1115: cannot load '{netlist}': {why}"));
    if !Path::new(netlist).is_file() {
        return Err(refused("cannot read the file"));
    }
    // The errors go into the answer.
    let nowhere = &mut std::io::sink();
    let first = |failed: crate::RunOutcome| {
        let (code, text) = failed.errors.into_iter().next().unwrap_or_default();
        refused(&format!("{code}: {text}"))
    };
    let library = if libraries.is_empty() {
        None
    } else {
        Some(parts_cmd::load(&libraries, nowhere).map_err(first)?)
    };
    let opt = ImportOptions {
        open_end: true,
        ..ImportOptions::default()
    };
    let flat = opt.flatten(&boards::read(netlist), library.is_some(), &[]);
    let mut sim = crate::import(&flat, library.as_ref(), &opt, nowhere).map_err(first)?;
    if !sim.transient {
        return Err(refused("it needs a .tran analysis"));
    }
    sim.settings.stop = FOREVER;
    let (nodes, currents) = sim.circuit.columns();
    let (names, places) = match &sim.parts {
        Some(view) => view.columns(&nodes, &currents),
        None => {
            let places = (0..nodes.len() + currents.len()).collect();
            let names = SimResult {
                nodes,
                currents,
                ..SimResult::default()
            };
            (names, places)
        }
    };
    let volts = names.nodes.iter().skip(1).map(|n| format!("v({n})"));
    let names = volts.chain(names.currents.iter().cloned());
    let columns = names.zip(places.into_iter().skip(1)).collect();
    Ok(Loaded { flat, sim, columns })
}

/// The samples of the signals `params` asks for.
fn get(params: &Map<String, Value>, columns: &[(String, usize)], r: &SimResult) -> Answer {
    only(params, &["signals", "from", "to"])?;
    let time = |key, default| match params.get(key) {
        None => Ok(default),
        Some(_) => number(params, key),
    };
    let (from, to) = (time("from", 0.0)?, time("to", f64::INFINITY)?);
    if from > to {
        return Err((INVALID_PARAMS, "\"from\" is after \"to\"".into()));
    }
    let wanted = match list(params, "signals")? {
        None => columns.iter().collect(),
        Some(names) => {
            let find = |n: &String| {
                let found = columns.iter().find(|c| c.0.eq_ignore_ascii_case(n));
                found.ok_or_else(|| (NO_SIGNAL, format!("E1114: unknown signal {n}")))
            };
            names.iter().map(find).collect::<Result<Vec<_>, _>>()?
        }
    };
    let first = r.samples.partition_point(|s| s.time < from);
    let last = r.samples.partition_point(|s| s.time <= to);
    let rows = &r.samples[first..last.max(first)];
    let mut signals = Map::new();
    for (name, place) in wanted {
        let value = |s: &lohuwika_core::sim::circuit::Sample| match place.checked_sub(s.volts.len())
        {
            Some(k) => s.amps[k],
            None => s.volts[*place],
        };
        signals.insert(name.clone(), rows.iter().map(value).collect());
    }
    let time: Vec<f64> = rows.iter().map(|s| s.time).collect();
    Ok(json!({"time": time, "signals": signals}))
}

/// A `snapshot` of the client.
struct Saved {
    id: u64,
    state: Snapshot,
    /// Values at that time of all parameters that changed before or after it.
    values: Vec<(Param, f64)>,
}

/// Time the run reached. After a failed `advance` the last accepted step is later than
/// [`Snapshot::time`].
fn reached(s: &Snapshot) -> f64 {
    s.time().max(s.solver_time())
}

fn engine(e: &lohuwika_core::Error) -> Failure {
    (ENGINE, e.message().to_owned())
}

/// Sessions without a netlist, and with one after the other.
fn serve(peer: &mut Peer<'_>) {
    let mut wanted = None;
    loop {
        let Some(request) = wanted.take().or_else(|| peer.next()) else {
            return;
        };
        match &request.method[..] {
            "load" => match load(&request.params) {
                Ok(loaded) => match run(peer, loaded, request.id) {
                    After::End => return,
                    After::NoNetlist => {}
                    After::Load(next) => wanted = Some(next),
                },
                Err(e) => peer.answer(request.id, Err(e)),
            },
            "stop" => {
                if stop(peer, request) {
                    return;
                }
            }
            _ => peer.answer(
                request.id,
                Err((NO_NETLIST, "E1110: no netlist loaded".into())),
            ),
        }
    }
}

/// Whether the session ends: not with wrong `params`.
fn stop(peer: &mut Peer<'_>, request: Request) -> bool {
    let answer = only(&request.params, &[]).map(|()| json!({}));
    let ends = answer.is_ok();
    peer.answer(request.id, answer);
    ends
}

/// What follows a loaded netlist.
enum After {
    End,
    NoNetlist,
    Load(Request),
}

/// New values, and where the run goes on with them.
struct Change {
    values: Vec<(Param, f64)>,
    from: Snapshot,
    id: Option<Value>,
}

/// Run a netlist until the next one. `id`: the `load` request.
fn run(peer: &mut Peer<'_>, mut net: Loaded, id: Option<Value>) -> After {
    let mut t = Transient::new();
    if let Err(e) = t.start(&net.sim.circuit, &net.sim.settings) {
        peer.answer(id, Err(engine(&e)));
        return After::NoNetlist;
    }
    let mut warnings: Vec<String> = net
        .sim
        .warnings
        .iter()
        .map(|w| w.format_with("warning"))
        .collect();
    let notices = net.sim.notices.iter().chain(&net.sim.temperature_notices);
    warnings.extend(notices.map(|n| n.format_with("notice")));
    if let Ok(r) = t.result() {
        warnings.extend(r.warning.lines().map(str::to_owned));
    }
    let names: Vec<&String> = net.columns.iter().map(|c| &c.0).collect();
    let answer = json!({"time": 0.0, "signals": names, "warnings": warnings});
    peer.answer(id, Ok(answer));

    let mut saved = Vec::new();
    let (mut last_id, mut told) = (0, 0);
    loop {
        let change = match follow(peer, &net, &mut t, &mut saved, &mut last_id, &mut told) {
            Ok(change) => change,
            Err(after) => return after,
        };
        let result = t.into_result().unwrap_or_default();
        let known = |s: &Saved, p| s.values.iter().any(|v| v.0 == p);
        for &(p, _) in &change.values {
            // The snapshots know the values that changed so far.
            let Some(old) = net.sim.param_value(p) else {
                continue;
            };
            saved
                .iter_mut()
                .filter(|s| !known(s, p))
                .for_each(|s| s.values.push((p, old)));
        }
        let changed = change.values.iter().all(|&(p, v)| net.sim.set_param(p, v));
        let time = reached(&change.from);
        t = match Transient::resume(&net.sim.circuit, &net.sim.settings, &change.from, result) {
            Ok(t) => t,
            Err(e) => {
                peer.answer(change.id, Err(engine(&e)));
                return After::NoNetlist;
            }
        };
        let answer = if changed {
            Ok(json!({"time": time}))
        } else {
            Err((BAD_VALUE, "E1112: the value is out of range".into()))
        };
        peer.answer(change.id, answer);
    }
}

/// Answer requests until a value changes.
fn follow(
    peer: &mut Peer<'_>,
    net: &Loaded,
    t: &mut Transient<'_>,
    saved: &mut Vec<Saved>,
    last_id: &mut u64,
    told: &mut usize,
) -> Result<Change, After> {
    while let Some(request) = peer.next() {
        let Request { id, method, params } = &request;
        let answer = match &method[..] {
            "load" => return Err(After::Load(request)),
            "stop" => {
                if stop(peer, request) {
                    return Err(After::End);
                }
                continue;
            }
            "advance" => advance(peer, t, params, id.as_ref(), told),
            "get" => t
                .result()
                .map_err(|e| engine(&e))
                .and_then(|r| get(params, &net.columns, r)),
            "snapshot" => only(params, &[])
                .and_then(|()| t.snapshot().map_err(|e| engine(&e)))
                .map(|state| {
                    *last_id += 1;
                    snapshot(net, saved, state, *last_id)
                }),
            "set_param" => match new_value(net, params) {
                Ok(value) => match t.snapshot() {
                    Ok(from) => {
                        return Ok(Change {
                            values: vec![value],
                            from,
                            id: request.id,
                        })
                    }
                    Err(e) => Err(engine(&e)),
                },
                Err(e) => Err(e),
            },
            _ => match find(saved, params) {
                Ok(k) => {
                    // They belong to a course that did not happen.
                    saved.truncate(k + 1);
                    let s = &saved[k];
                    if s.values
                        .iter()
                        .any(|&(p, v)| net.sim.param_value(p) != Some(v))
                    {
                        return Ok(Change {
                            values: s.values.clone(),
                            from: s.state.clone(),
                            id: request.id,
                        });
                    }
                    t.restore(&s.state)
                        .map(|()| json!({"time": reached(&s.state)}))
                        .map_err(|e| engine(&e))
                }
                Err(e) => Err(e),
            },
        };
        peer.answer(request.id, answer);
    }
    Err(After::End)
}

fn snapshot(net: &Loaded, saved: &mut Vec<Saved>, state: Snapshot, id: u64) -> Value {
    // Every snapshot has the same parameters, see `run`.
    let values = saved.last().map_or(Vec::new(), |s| {
        let now = |&(p, _): &(Param, f64)| Some((p, net.sim.param_value(p)?));
        s.values.iter().filter_map(now).collect()
    });
    let answer = json!({"id": id, "time": reached(&state)});
    saved.push(Saved { id, state, values });
    answer
}

/// Index in `saved` of the snapshot that `restore` names.
fn find(saved: &[Saved], params: &Map<String, Value>) -> Result<usize, Failure> {
    only(params, &["id"])?;
    let id = params
        .get("id")
        .ok_or_else(|| needs("id", "the id of a snapshot"))?;
    let k = saved.iter().position(|s| id.as_u64() == Some(s.id));
    k.ok_or_else(|| (NO_SNAPSHOT, format!("E1113: unknown snapshot {id}")))
}

/// The parameter and the value of `set_param`.
fn new_value(net: &Loaded, params: &Map<String, Value>) -> Result<(Param, f64), Failure> {
    only(params, &["element", "key", "value"])?;
    let (element, key) = (text(params, "element")?, text(params, "key")?);
    let value = number(params, "value")?;
    let Some(p) = net.sim.param(&net.flat, element, key) else {
        let text = format!("E1111: unknown parameter {element}.{key}");
        return Err((NO_PARAMETER, text));
    };
    if p.positive() && value <= 0.0 {
        return Err((BAD_VALUE, format!("E1112: {element}.{key} must be > 0")));
    }
    Ok((p, value))
}

/// Run on, with `progress` messages. `told`: number of notices of the run the client has.
fn advance(
    peer: &mut Peer<'_>,
    t: &mut Transient<'_>,
    params: &Map<String, Value>,
    id: Option<&Value>,
    told: &mut usize,
) -> Answer {
    only(params, &["until"])?;
    let until = number(params, "until")?;
    // After a `restore` the later ones are gone, and come again.
    *told = (*told).min(t.result().map_or(0, |r| r.notices.len()));
    let mut shown = Instant::now();
    let done = t.advance_while(until, &mut |now| {
        if shown.elapsed() >= PROGRESS {
            shown = Instant::now();
            let params = json!({"id": id, "time": now, "until": until});
            peer.send(&json!({"jsonrpc": "2.0", "method": "progress", "params": params}));
        }
        peer.go_on()
    });
    let done = done.map_err(|e| engine(&e))?;
    let r = t.result().map_err(|e| engine(&e))?;
    let new = r.notices.get(*told..).unwrap_or_default();
    *told = r.notices.len();
    Ok(json!({"time": t.time(), "done": done, "notices": new}))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LoHuWiKa#381: the time for the last requests counts from the end of the input, not from the
    /// moment a request notices it.
    #[test]
    fn the_last_requests_count_from_the_end_of_the_input() {
        let (_send, lines) = channel();
        let ended = Arc::new(OnceLock::new());
        let mut out = Vec::new();
        let mut peer = Peer::new(lines, ended.clone(), &mut out);
        assert!(peer.go_on());
        std::thread::sleep(Duration::from_millis(20));
        let now = Instant::now();
        assert_eq!(ended.set(now - LAST_REQUESTS), Ok(()));
        assert!(!peer.go_on());
        assert!(LATEST_END > LAST_REQUESTS);
    }

    fn refused(line: &str) -> (Option<Value>, Failure) {
        parse(line.as_bytes()).err().expect(line)
    }

    #[test]
    fn a_line_that_is_no_request_names_the_reason() {
        for (line, id, why) in [
            ("[]", Value::Null, "one JSON object per line"),
            (r#"{"id":1}"#, json!(1), "\"jsonrpc\" must be \"2.0\""),
            (
                r#"{"jsonrpc":"2.0","id":[1],"method":"stop"}"#,
                Value::Null,
                "\"id\" must be a string or a number",
            ),
            (
                r#"{"jsonrpc":"2.0","id":"a","method":2}"#,
                json!("a"),
                "\"method\" must be a string",
            ),
        ] {
            let text = format!("Invalid Request: {why}");
            assert_eq!(refused(line), (Some(id), (INVALID_REQUEST, text)), "{line}");
        }
        assert_eq!(refused("{").1 .0, PARSE);
    }

    #[test]
    fn a_notification_keeps_no_id_and_params_must_be_an_object() {
        let r = parse(br#"{"jsonrpc":"2.0","method":"stop"}"#)
            .ok()
            .expect("request");
        assert_eq!((r.id, r.method.as_str()), (None, "stop"));
        assert!(r.params.is_empty());
        let (id, failure) = refused(r#"{"jsonrpc":"2.0","id":1,"method":"get","params":[]}"#);
        let text = "\"params\" must be an object".to_owned();
        assert_eq!((id, failure), (Some(json!(1)), (INVALID_PARAMS, text)));
    }

    fn params(v: Value) -> Map<String, Value> {
        v.as_object().expect("object").clone()
    }

    #[test]
    fn a_number_may_be_a_text_as_in_a_netlist() {
        let p = params(json!({"a": "4.7k", "b": 2, "c": "x", "d": true, "e": "1e999"}));
        assert_eq!(number(&p, "a"), Ok(4700.0));
        assert_eq!(number(&p, "b"), Ok(2.0));
        for key in ["c", "d", "e", "missing"] {
            let text = format!("\"{key}\" must be a number, or a text such as \"4.7k\"");
            assert_eq!(number(&p, key), Err((INVALID_PARAMS, text)), "{key}");
        }
    }

    #[test]
    fn get_returns_the_rows_from_and_to_both_included() {
        use lohuwika_core::sim::circuit::Sample;
        let sample = |time: f64| Sample {
            time,
            volts: vec![0.0, 2.0 * time],
            amps: vec![-time],
        };
        let r = SimResult {
            samples: vec![sample(1.0), sample(2.0), sample(3.0), sample(4.0)],
            ..SimResult::default()
        };
        // Place 2 is past the two node voltages: the first current.
        let columns = [("v(a)".to_owned(), 1), ("I(R1)".to_owned(), 2)];
        let ask = |v: Value| get(&params(v), &columns, &r);
        assert_eq!(
            ask(json!({"from": 2, "to": 3, "signals": ["i(r1)"]})),
            Ok(json!({"time": [2.0, 3.0], "signals": {"I(R1)": [-2.0, -3.0]}}))
        );
        assert_eq!(
            ask(json!({"from": 5})),
            Ok(json!({"time": [], "signals": {"v(a)": [], "I(R1)": []}}))
        );
        assert_eq!(
            ask(json!({"from": 3, "to": 2})),
            Err((INVALID_PARAMS, "\"from\" is after \"to\"".to_owned()))
        );
        assert_eq!(
            ask(json!({"signals": ["v(b)"]})),
            Err((NO_SIGNAL, "E1114: unknown signal v(b)".to_owned()))
        );
    }
}
