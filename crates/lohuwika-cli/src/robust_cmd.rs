// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika robust <netlist>` (LoHuWiKa#100): one fault per variant (open, short, drift of
//! one part), the same `.tran` and `.check` lines per variant, a table fault -> failed
//! checks. Format: `docs/api/robust.md`.

use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use lohuwika_spice::fault::{self, Fault, FaultKind};
use lohuwika_spice::import::{build_simulation, ImportOptions};
use lohuwika_spice::measure::{evaluate, Outcome, Verdict};
use lohuwika_spice::netlist::{flatten, step_sweep, FlatNetlist, FlattenOptions};
use serde_json::{json, Value};

use crate::outputs::Files;
use crate::report::{self, usage_code};
use crate::{boards, print_warnings, usage_error, EXIT_INPUT, EXIT_OK};

/// Version of the JSON format.
const ROBUST_VERSION: &str = "1.0";
/// Default drift in percent.
const DEFAULT_DRIFT: f64 = 20.0;

/// Options of `lohuwika robust`.
struct Options {
    netlist: String,
    kinds: Vec<FaultKind>,
    drift: f64,
    parts: Option<Vec<String>>,
    json: Option<String>,
    threads: usize,
}

/// Result of one run (baseline or variant).
struct RunResult {
    outcomes: Vec<Outcome>,
    /// Import or simulation error: code and message (the variant did not converge).
    error: Option<(String, String)>,
    /// Engine warnings, one per line, also of a failed run (LoHuWiKa#159).
    warning: String,
}

impl RunResult {
    fn failed_checks(&self) -> Vec<&str> {
        self.outcomes
            .iter()
            .filter(|o| o.verdict == Verdict::Fail)
            .map(|o| o.name.as_str())
            .collect()
    }

    fn breaks(&self) -> bool {
        self.error.is_some() || !self.failed_checks().is_empty()
    }

    /// `pass`, `breaks: <check>, ...` or `breaks: no convergence (<code>: <message>)`.
    fn text(&self) -> String {
        if let Some((code, message)) = &self.error {
            return format!("breaks: no convergence ({code}: {message})");
        }
        let failed = self.failed_checks();
        if failed.is_empty() {
            "pass".to_owned()
        } else {
            format!("breaks: {}", failed.join(", "))
        }
    }
}

/// Value after an option, or a usage error.
fn option_value<'a>(args: &'a [String], k: usize, what: &str) -> Result<&'a str, String> {
    args.get(k + 1)
        .map(String::as_str)
        .ok_or_else(|| format!("option {} needs {what}", args[k]))
}

/// Parse the command line; `Err` holds the exit code after the message.
fn parse(args: &[String], err: &mut dyn Write) -> Result<Options, i32> {
    let mut o = Options {
        netlist: String::new(),
        kinds: vec![FaultKind::Open, FaultKind::Short],
        drift: DEFAULT_DRIFT,
        parts: None,
        json: None,
        threads: std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
    };
    let mut k = 0;
    while k < args.len() {
        let a = args[k].as_str();
        let needs = match a {
            "--faults" => "a list of faults",
            "--drift" => "a percentage",
            "--parts" => "a list of parts",
            "--json" => "a file name",
            "--threads" => "a number",
            _ if a.starts_with('-') => {
                return Err(usage_error(err, &format!("unknown option '{a}'")));
            }
            _ if o.netlist.is_empty() => {
                o.netlist = a.to_owned();
                k += 1;
                continue;
            }
            _ => return Err(usage_error(err, "more than one netlist given")),
        };
        let v = option_value(args, k, needs).map_err(|m| usage_error(err, &m))?;
        match a {
            "--faults" => {
                let mut kinds = Vec::new();
                for name in v.split(',') {
                    let Some(kind) = FaultKind::parse(name) else {
                        return Err(usage_code(
                            err,
                            "E1315",
                            &format!("unknown fault '{name}'; known: open, short, drift"),
                        ));
                    };
                    kinds.push(kind);
                }
                o.kinds = kinds;
            }
            "--drift" => {
                o.drift = match v.parse::<f64>() {
                    Ok(d) if d > 0.0 && d < 100.0 => d,
                    _ => return Err(usage_code(err, "E1313", "--drift must be > 0 and < 100")),
                };
            }
            "--parts" => o.parts = Some(v.split(',').map(str::to_owned).collect()),
            "--json" => o.json = Some(v.to_owned()),
            _ => {
                o.threads = match v.parse::<usize>() {
                    Ok(n) if n >= 1 => n,
                    _ => {
                        return Err(usage_code(
                            err,
                            "E1314",
                            "--threads must be a whole number of at least 1",
                        ))
                    }
                };
            }
        }
        k += 2;
    }
    if o.netlist.is_empty() {
        return Err(usage_error(err, "robust needs a netlist file"));
    }
    Ok(o)
}

/// Import and simulate `net`; measurements, or the error that stopped the run.
fn simulate(net: &FlatNetlist) -> RunResult {
    let mut warning = String::new();
    let sim = match build_simulation(net, &ImportOptions::default()) {
        Ok(s) => s,
        Err(e) => {
            let (code, message) = e.diagnostics().first().map_or(
                (report::INPUT.to_owned(), e.to_string()),
                report::diagnostic,
            );
            return RunResult {
                outcomes: Vec::new(),
                error: Some((code, message)),
                warning,
            };
        }
    };
    let (outcomes, error) = match sim.circuit.run_with_warning(&sim.settings, &mut warning) {
        Ok(result) => (evaluate(&sim.measures, &result), None),
        Err(e) => {
            let message = format!("simulation failed: {}", e.message());
            (Vec::new(), Some((report::RUN.to_owned(), message)))
        }
    };
    RunResult {
        outcomes,
        error,
        warning,
    }
}

/// Run every variant on `threads` threads; results in the order of `faults`.
fn run_variants(net: &FlatNetlist, faults: &[Fault], threads: usize) -> Vec<RunResult> {
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<RunResult>>> = faults.iter().map(|_| Mutex::new(None)).collect();
    let work = || loop {
        let k = next.fetch_add(1, Ordering::Relaxed);
        let Some(f) = faults.get(k) else { break };
        let r = simulate(&fault::apply(net, f));
        *slots[k]
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(r);
    };
    std::thread::scope(|s| {
        for _ in 1..threads.min(faults.len()) {
            s.spawn(work);
        }
        work();
    });
    slots
        .into_iter()
        .map(|m| {
            m.into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .expect("every variant ran")
        })
        .collect()
}

/// Name of a fault in the table: `open`, `drift +20%`.
fn fault_name(f: &Fault) -> String {
    if f.detail.is_empty() {
        f.kind.as_str().to_owned()
    } else {
        format!("{} {}", f.kind.as_str(), f.detail)
    }
}

/// Rows `cells` aligned in columns, separated by ` | `.
fn table(rows: &[Vec<String>], out: &mut dyn Write) {
    let mut width = vec![0usize; rows.first().map_or(0, Vec::len)];
    for r in rows {
        for (w, c) in width.iter_mut().zip(r) {
            *w = (*w).max(c.chars().count());
        }
    }
    for r in rows {
        let cells: Vec<String> = r
            .iter()
            .zip(&width)
            .map(|(c, w)| format!("{c:<w$}"))
            .collect();
        let _ = writeln!(out, "{}", cells.join(" | ").trim_end());
    }
}

/// Per part in netlist order: name, faults, breaking faults.
fn criticality(faults: &[Fault], results: &[RunResult]) -> Vec<(String, usize, usize)> {
    let mut parts: Vec<(String, usize, usize)> = Vec::new();
    for (f, r) in faults.iter().zip(results) {
        if !matches!(parts.last(), Some(p) if p.0 == f.part) {
            parts.push((f.part.clone(), 0, 0));
        }
        if let Some(p) = parts.last_mut() {
            p.1 += 1;
            p.2 += usize::from(r.breaks());
        }
    }
    parts
}

fn outcomes_json(outcomes: &[Outcome]) -> Value {
    Value::Array(
        outcomes
            .iter()
            .map(|o| {
                json!({
                    "name": o.name,
                    "value": o.value,
                    "result": o.verdict.as_str(),
                })
            })
            .collect(),
    )
}

/// The JSON document (`docs/api/robust.md`); no times, so it does not depend on threads.
fn document(o: &Options, base: &RunResult, faults: &[Fault], results: &[RunResult]) -> Value {
    let breaking = results.iter().filter(|r| r.breaks()).count();
    let variants: Vec<Value> = faults
        .iter()
        .zip(results)
        .map(|(f, r)| {
            json!({
                "part": f.part,
                "fault": f.kind.as_str(),
                "detail": f.detail,
                "result": if r.breaks() { "breaks" } else { "pass" },
                "failed_checks": r.failed_checks(),
                "error": r.error.as_ref().map(|(code, message)| json!({
                    "code": code,
                    "message": message,
                })),
                "measurements": outcomes_json(&r.outcomes),
            })
        })
        .collect();
    let parts: Vec<Value> = criticality(faults, results)
        .into_iter()
        .map(|(part, n, k)| json!({"part": part, "faults": n, "breaking": k}))
        .collect();
    json!({
        "robust_version": ROBUST_VERSION,
        "lohuwika": lohuwika_core::version::version(),
        "netlist": o.netlist,
        "faults": o.kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>(),
        "drift_percent": o.drift,
        "baseline": { "measurements": outcomes_json(&base.outcomes) },
        "variants": variants,
        "parts": parts,
        "summary": { "faults": faults.len(), "breaking": breaking },
    })
}

/// The `robust` command.
pub(crate) fn robust_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut o = match parse(args, err) {
        Ok(o) => o,
        Err(code) => return code,
    };
    o.kinds.sort_unstable();
    o.kinds.dedup();
    let netlist = o.netlist.as_str();
    let files = Files::default()
        .output("--json", o.json.as_deref().unwrap_or_default())
        .netlist(netlist, &[]);
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    if File::open(netlist).is_err() {
        let _ = writeln!(err, "lohuwika: error: cannot read '{netlist}'");
        return EXIT_INPUT;
    }
    let deck = boards::read(netlist);
    let net = flatten(&deck, &FlattenOptions::default());
    let parts = match &o.parts {
        None => fault::default_parts(&net),
        Some(names) => {
            let mut parts = Vec::new();
            for name in names {
                match fault::find_part(&net, name) {
                    Some(k) => parts.push(k),
                    None => {
                        return usage_code(err, "E1312", &format!("unknown part '{name}'"));
                    }
                }
            }
            parts
        }
    };

    // Baseline: import errors as `lohuwika run` shows them.
    let sim = match crate::import(&net, None, &ImportOptions::default(), err) {
        Ok(s) => s,
        Err(failed) => return failed.code,
    };
    for w in &sim.warnings {
        let _ = writeln!(err, "{}", w.format_with("warning"));
    }
    boards::print_notices(&sim.board_notices, err);
    crate::temperature_notices(&sim, err);
    if !sim.transient {
        // Every variant runs a transient; `.meas ac` and `.meas dc` have no value there.
        let _ = writeln!(
            err,
            "{netlist}: error E1316: robust needs a .tran analysis in the netlist"
        );
        return EXIT_INPUT;
    }
    // LoHuWiKa#324: every run here would see only the value of the `.param` line.
    match step_sweep(&deck) {
        Ok(None) => {}
        Ok(Some(_)) => {
            let _ = writeln!(err, "{netlist}: error: robust cannot be used with .step");
            return EXIT_INPUT;
        }
        Err(e) => return crate::step_refused(&e, err),
    }
    if !sim.measures.iter().any(|m| m.check.is_some()) {
        let _ = writeln!(
            err,
            "{netlist}: error E1310: robust needs at least one .check in the netlist"
        );
        return EXIT_INPUT;
    }
    drop(sim);
    let base = simulate(&net);
    print_warnings(err, "base: ", &base.warning);
    if let Some((code, message)) = &base.error {
        let _ = writeln!(err, "{netlist}: error {code}: baseline run: {message}");
        return EXIT_INPUT;
    }
    if let Some(name) = base.failed_checks().first() {
        let _ = writeln!(
            err,
            "{netlist}: error E1311: baseline run fails check '{name}'; fix it before the robustness test"
        );
        return EXIT_INPUT;
    }

    let faults = fault::faults(&net, &parts, &o.kinds, o.drift / 100.0);
    let results = run_variants(&net, &faults, o.threads);
    for (f, r) in faults.iter().zip(&results) {
        print_warnings(err, &format!("{} {}: ", f.part, fault_name(f)), &r.warning);
    }

    let mut rows = vec![
        vec!["part".to_owned(), "fault".to_owned(), "result".to_owned()],
        vec!["-".to_owned(), "baseline".to_owned(), base.text()],
    ];
    for (f, r) in faults.iter().zip(&results) {
        rows.push(vec![f.part.clone(), fault_name(f), r.text()]);
    }
    table(&rows, out);
    let _ = writeln!(out);
    let mut rows = vec![vec![
        "part".to_owned(),
        "faults".to_owned(),
        "breaking".to_owned(),
    ]];
    for (part, n, k) in criticality(&faults, &results) {
        rows.push(vec![part, n.to_string(), k.to_string()]);
    }
    table(&rows, out);
    let breaking = results.iter().filter(|r| r.breaks()).count();
    let _ = writeln!(
        out,
        "robust: {} faults, {breaking} break at least one check",
        faults.len()
    );

    if let Some(path) = &o.json {
        let doc = document(&o, &base, &faults, &results);
        let text = serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n";
        if std::fs::write(path, text).is_err() {
            let _ = writeln!(err, "lohuwika: error: cannot write '{path}'");
            return EXIT_INPUT;
        }
    }
    EXIT_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(verdicts: &[(&str, Verdict)], error: Option<(&str, &str)>) -> RunResult {
        let outcome = |&(name, verdict): &(&str, Verdict)| Outcome {
            name: name.to_owned(),
            value: None,
            time: None,
            unit: String::new(),
            check: None,
            verdict,
            reason: None,
        };
        RunResult {
            outcomes: verdicts.iter().map(outcome).collect(),
            error: error.map(|(c, m)| (c.to_owned(), m.to_owned())),
            warning: String::new(),
        }
    }

    #[test]
    fn a_variant_breaks_by_a_failed_check_or_by_no_result() {
        let pass = result(&[("a", Verdict::Pass), ("b", Verdict::Unchecked)], None);
        assert_eq!((pass.breaks(), pass.text()), (false, "pass".to_owned()));
        let fail = result(&[("a", Verdict::Fail), ("b", Verdict::Fail)], None);
        assert_eq!(
            (fail.breaks(), fail.text()),
            (true, "breaks: a, b".to_owned())
        );
        let gone = result(&[], Some(("E1013", "no")));
        let want = "breaks: no convergence (E1013: no)".to_owned();
        assert_eq!((gone.breaks(), gone.text()), (true, want));
    }

    #[test]
    fn the_table_aligns_characters_and_ends_no_line_with_spaces() {
        let rows = |list: &[[&str; 2]]| -> Vec<Vec<String>> {
            list.iter()
                .map(|r| r.iter().map(|c| (*c).to_owned()).collect())
                .collect()
        };
        let mut out = Vec::new();
        // The micro sign is two bytes and one column.
        table(&rows(&[["\u{b5}F", "x"], ["a", ""]]), &mut out);
        assert_eq!(out, "\u{b5}F | x\na  |\n".as_bytes());
        out.clear();
        table(&[], &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn faults_and_breaks_are_counted_per_part() {
        let fault = |part: &str| Fault {
            element: 0,
            part: part.to_owned(),
            kind: FaultKind::Open,
            detail: String::new(),
            change: fault::Change::OpenPin(0),
        };
        let faults = [fault("r1"), fault("r1"), fault("c1")];
        let results = [
            result(&[("a", Verdict::Fail)], None),
            result(&[("a", Verdict::Pass)], None),
            result(&[("a", Verdict::Pass)], None),
        ];
        assert_eq!(
            criticality(&faults, &results),
            [("r1".to_owned(), 2, 1), ("c1".to_owned(), 1, 0)]
        );
    }
}
