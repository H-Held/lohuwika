// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Run report files of `lohuwika run --report json|junit|html <file>` (LoHuWiKa#055). Format:
//! `docs/api/report.md`, schema `docs/api/report.schema.json`.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use lohuwika_spice::import::Diagnostic;
use lohuwika_spice::measure::{Outcome, Verdict};
use lohuwika_spice::parts::power::StateUse;
use lohuwika_spice::parts::LimitViolation;
use serde_json::{json, Value};

use crate::comm_cmd::Override;
use crate::html_report::Page;
use crate::measure_cmd::{num, value_text};
use crate::{FastMode, RunOutcome, EXIT_CHECK, EXIT_OK, EXIT_USAGE};

/// Version of the report format.
pub(crate) const REPORT_VERSION: &str = "1.4";
/// Code of netlist errors that have no own code (file not readable, invalid line).
pub(crate) const INPUT: &str = "E1012";
/// Code of a failed simulation or an unwritable CSV file.
pub(crate) const RUN: &str = "E1013";

/// Report file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Json,
    Junit,
    /// LoHuWiKa#071.
    Html,
}

impl Format {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "json" => Some(Format::Json),
            "junit" => Some(Format::Junit),
            "html" => Some(Format::Html),
            _ => None,
        }
    }
}

/// Usage error with a code: `lohuwika: error E10nn: <msg>`, hint, exit 2.
pub(crate) fn usage_code(err: &mut dyn Write, code: &str, msg: &str) -> i32 {
    let _ = writeln!(err, "lohuwika: error {code}: {msg}");
    let _ = writeln!(err, "Run 'lohuwika --help' for usage.");
    EXIT_USAGE
}

/// Code and text of an import diagnostic: its own code (`E1000: ...`) or [`INPUT`]; text
/// `<file>:<line>: <message>`.
pub(crate) fn diagnostic(d: &Diagnostic) -> (String, String) {
    let m = d.message.as_str();
    // Byte compare: `E` and four ASCII digits, so `m[..5]` and `m[6..]` below are on
    // char boundaries (a message like `E123ä` must not panic).
    let b = m.as_bytes();
    let coded =
        b.len() > 6 && b[0] == b'E' && b[1..5].iter().all(u8::is_ascii_digit) && b[5] == b':';
    let (code, text) = if coded {
        (m[..5].to_owned(), m[6..].trim_start())
    } else {
        (INPUT.to_owned(), m)
    };
    let place = match (d.file.is_empty(), d.line) {
        (true, _) => String::new(),
        (false, 0) => format!("{}: ", d.file),
        (false, line) => format!("{}:{line}: ", d.file),
    };
    (code, format!("{place}{text}"))
}

/// A violated limit of a library part.
pub(crate) fn limit_json(v: &LimitViolation) -> Value {
    json!({
        "instance": v.instance,
        "part": v.part,
        "effect": v.effect,
        "name": v.name,
        "unit": v.unit,
        "worst": v.worst,
        "worst_at": v.worst_at,
        "limit": v.limit,
        "side": if v.below { "min" } else { "max" },
        "first": v.first,
        "outside": v.outside,
        "message": v.message,
    })
}

/// Everything a report file holds.
pub(crate) struct Report {
    pub(crate) netlist: String,
    pub(crate) status: &'static str,
    pub(crate) duration_ms: u64,
    pub(crate) outcomes: Vec<Outcome>,
    pub(crate) errors: Vec<(String, String)>,
    power: Vec<StateUse>,
    limits: Option<Vec<LimitViolation>>,
    mode: FastMode,
    /// Changed timing tolerances (LoHuWiKa#041).
    pub(crate) comm: Vec<Override>,
}

impl Report {
    pub(crate) fn new(netlist: &str, run: &RunOutcome, mode: FastMode, took: Duration) -> Self {
        let status = match run.code {
            EXIT_OK => "ok",
            EXIT_CHECK => "failed",
            _ => "error",
        };
        Self {
            netlist: netlist.to_owned(),
            status,
            duration_ms: u64::try_from(took.as_millis()).unwrap_or(u64::MAX),
            outcomes: run.outcomes.clone(),
            errors: run.errors.clone(),
            power: run.power.clone(),
            limits: run.limits.clone(),
            mode,
            comm: Vec::new(),
        }
    }

    /// The JSON object (R1).
    pub(crate) fn json(&self) -> Value {
        let measurements: Vec<Value> = self
            .outcomes
            .iter()
            .map(|o| {
                json!({
                    "name": o.name,
                    "value": o.value,
                    "time": o.time,
                    "unit": o.unit,
                    "min": o.check.and_then(|c| c.min),
                    "max": o.check.and_then(|c| c.max),
                    "result": o.verdict.as_str(),
                })
            })
            .collect();
        let errors: Vec<Value> = self
            .errors
            .iter()
            .map(|(code, message)| json!({ "code": code, "message": message }))
            .collect();
        let mut doc = json!({
            "report_version": REPORT_VERSION,
            "lohuwika": lohuwika_core::version::version(),
            "netlist": self.netlist,
            "status": self.status,
            "duration_ms": self.duration_ms,
            "measurements": measurements,
            "errors": errors,
        });
        // Only in fast mode (LoHuWiKa#164).
        if let Some(asked) = self.mode.asked {
            doc["mode"] = json!("fast");
            doc["fast_level_asked"] = json!(asked);
            doc["fast_level"] = json!(self.mode.used);
        }
        // Only with changed timing tolerances (LoHuWiKa#041).
        if !self.comm.is_empty() {
            doc["comm_overrides"] = self.comm.iter().map(Override::json).collect();
        }
        // Only with parts that have power states (LoHuWiKa#106).
        if !self.power.is_empty() {
            let row = |u: &StateUse| {
                json!({
                    "part": u.part,
                    "domain": u.domain,
                    "state": u.state,
                    "time_s": u.seconds,
                    "energy_j": u.joules,
                })
            };
            doc["power_states"] = self.power.iter().map(row).collect();
        }
        // Only with library parts that declare limits (LoHuWiKa#177).
        if let Some(limits) = &self.limits {
            doc["limits"] = limits.iter().map(limit_json).collect();
        }
        doc
    }

    /// JUnit XML (R2): one testcase per `.check`, or one testcase `simulation` with the
    /// error when the run stopped with exit code 1.
    pub(crate) fn junit(&self) -> String {
        let suite = Path::new(&self.netlist).file_name().map_or_else(
            || self.netlist.clone(),
            |n| n.to_string_lossy().into_owned(),
        );
        let mut cases = String::new();
        let (mut tests, mut failures, mut errors) = (0, 0, 0);
        if self.status == "error" {
            tests = 1;
            errors = 1;
            let text: Vec<String> = self
                .errors
                .iter()
                .map(|(code, message)| format!("{code}: {message}"))
                .collect();
            testcase(
                &mut cases,
                "simulation",
                &suite,
                Some(("error", &text.join("; "))),
            );
        } else {
            for o in self
                .outcomes
                .iter()
                .filter(|o| o.verdict != Verdict::Unchecked)
            {
                tests += 1;
                if o.verdict == Verdict::Fail {
                    failures += 1;
                    testcase(
                        &mut cases,
                        &o.name,
                        &suite,
                        Some(("failure", &failure_text(o))),
                    );
                } else {
                    testcase(&mut cases, &o.name, &suite, None);
                }
            }
        }
        // JUnit properties of the suite: fast mode (LoHuWiKa#164), changed timing tolerances
        // (LoHuWiKa#041).
        let mut list = Vec::new();
        if let Some(asked) = self.mode.asked {
            let used = self
                .mode
                .used
                .map_or_else(|| "normal".to_owned(), |l| l.to_string());
            list.push(("mode", "fast".to_owned()));
            list.push(("fast_level_asked", asked.to_string()));
            list.push(("fast_level", used));
        }
        list.extend(self.comm.iter().map(|o| ("comm_tolerance", o.notice())));
        let mut properties = String::new();
        for (name, value) in &list {
            let value = attr(value);
            let _ = writeln!(
                properties,
                "    <property name=\"{name}\" value=\"{value}\"/>"
            );
        }
        if !list.is_empty() {
            properties = format!("  <properties>\n{properties}  </properties>\n");
        }
        // Milliseconds as seconds with 3 decimals: no float rounding.
        let time = format!("{}.{:03}", self.duration_ms / 1000, self.duration_ms % 1000);
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite name=\"{}\" tests=\"{tests}\" failures=\"{failures}\" errors=\"{errors}\" time=\"{time}\">\n{properties}{cases}</testsuite>\n",
            attr(&suite)
        )
    }
}

/// One `<testcase>` line, with an optional child element `(tag, message)`.
fn testcase(cases: &mut String, name: &str, class: &str, child: Option<(&str, &str)>) {
    let head = format!(
        "  <testcase name=\"{}\" classname=\"{}\"",
        attr(name),
        attr(class)
    );
    let _ = match child {
        Some((tag, message)) => writeln!(
            cases,
            "{head}>\n    <{tag} message=\"{}\"/>\n  </testcase>",
            attr(message)
        ),
        None => writeln!(cases, "{head}/>"),
    };
}

/// `value <v> <unit> outside [<min>, <max>]` (R2); `undefined` for an undefined value.
fn failure_text(o: &Outcome) -> String {
    format!(
        "value {} {} outside [{}, {}]",
        value_text(o),
        o.unit,
        num(o.check.and_then(|c| c.min)),
        num(o.check.and_then(|c| c.max))
    )
}

/// Text for an XML attribute value in double quotes: `&`, `<`, `>`, `"`, `'` and control
/// characters escaped; characters XML 1.0 forbids become U+FFFD.
pub(crate) fn attr(text: &str) -> String {
    let mut s = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            '\'' => s.push_str("&apos;"),
            '\t' | '\n' | '\r' => {
                let _ = write!(s, "&#{};", u32::from(c));
            }
            c if u32::from(c) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => s.push('\u{FFFD}'),
            c => s.push(c),
        }
    }
    s
}

/// Write the report in `format` to `path`; `page`: what only the HTML page shows.
pub(crate) fn write(report: &Report, page: &Page, format: Format, path: &str) -> io::Result<()> {
    let text = match format {
        Format::Json => {
            let mut t = serde_json::to_string_pretty(&report.json()).map_err(io::Error::other)?;
            t.push('\n');
            t
        }
        Format::Junit => report.junit(),
        Format::Html => page.html(report),
    };
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_spice::measure::Check;

    #[test]
    fn attribute_escaping() {
        assert_eq!(
            attr(r#"a<b>&"c"'d'"#),
            "a&lt;b&gt;&amp;&quot;c&quot;&apos;d&apos;"
        );
        assert_eq!(attr("x\ny\u{1}"), "x&#10;y\u{FFFD}");
    }

    #[test]
    fn diagnostic_code_and_place() {
        let d = Diagnostic {
            file: "a.cir".into(),
            line: 3,
            message: "E1000: .meas m: unknown signal 'v(x)'".into(),
        };
        assert_eq!(
            diagnostic(&d),
            (
                "E1000".into(),
                "a.cir:3: .meas m: unknown signal 'v(x)'".into()
            )
        );
        let d = Diagnostic {
            file: "a.cir".into(),
            line: 0,
            message: "no .tran".into(),
        };
        assert_eq!(diagnostic(&d), ("E1012".into(), "a.cir: no .tran".into()));
    }

    #[test]
    fn diagnostic_with_multibyte_text_after_e_is_not_coded() {
        let d = Diagnostic {
            file: String::new(),
            line: 0,
            message: "E123\u{e4}: x".into(),
        };
        assert_eq!(diagnostic(&d), ("E1012".into(), "E123\u{e4}: x".into()));
    }

    fn outcome(name: &str, value: Option<f64>, check: Option<Check>, verdict: Verdict) -> Outcome {
        Outcome {
            name: name.into(),
            value,
            time: None,
            unit: "V".into(),
            check,
            verdict,
            reason: None,
        }
    }

    /// Exact JUnit text: testcase lines, failure text, `time` as seconds with 3 decimals.
    #[test]
    fn junit_text_of_checks_and_of_an_error() {
        let min_only = Some(Check {
            min: Some(1.0),
            max: None,
        });
        let report = Report {
            netlist: "dir/n.cir".into(),
            status: "failed",
            duration_ms: 1234,
            outcomes: vec![
                outcome("a", Some(2.5), min_only, Verdict::Pass),
                outcome("b<", None, min_only, Verdict::Fail),
                outcome("c", Some(0.5), None, Verdict::Unchecked),
            ],
            errors: Vec::new(),
            power: Vec::new(),
            limits: None,
            // TC-164-2: new field (LoHuWiKa#164); normal mode, expected text unchanged.
            mode: FastMode::default(),
            // TC-041-1: new field (LoHuWiKa#041); no change, expected text unchanged.
            comm: Vec::new(),
        };
        assert_eq!(
            report.junit(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <testsuite name=\"n.cir\" tests=\"2\" failures=\"1\" errors=\"0\" time=\"1.234\">\n\
             \x20 <testcase name=\"a\" classname=\"n.cir\"/>\n\
             \x20 <testcase name=\"b&lt;\" classname=\"n.cir\">\n\
             \x20   <failure message=\"value undefined V outside [1, -]\"/>\n\
             \x20 </testcase>\n\
             </testsuite>\n"
        );
        let report = Report {
            netlist: "n.cir".into(),
            status: "error",
            duration_ms: 5,
            outcomes: Vec::new(),
            errors: vec![
                ("E1012".into(), "x: y".into()),
                ("E1013".into(), "z".into()),
            ],
            power: Vec::new(),
            limits: None,
            mode: FastMode::default(),
            comm: Vec::new(),
        };
        assert_eq!(
            report.junit(),
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <testsuite name=\"n.cir\" tests=\"1\" failures=\"0\" errors=\"1\" time=\"0.005\">\n\
             \x20 <testcase name=\"simulation\" classname=\"n.cir\">\n\
             \x20   <error message=\"E1012: x: y; E1013: z\"/>\n\
             \x20 </testcase>\n\
             </testsuite>\n"
        );
    }
}
