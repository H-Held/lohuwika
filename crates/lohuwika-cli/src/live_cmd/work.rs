// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! What runs for one state of the board (LoHuWiKa#113): the layout checks, then the Monte Carlo
//! analysis with the values of the layout.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use lohuwika_layout::board::{self, Board};
use lohuwika_layout::config::{Config, LiveSource};
use lohuwika_layout::live::{check, value, Checked};
use lohuwika_layout::LayoutError;
use lohuwika_spice::import::ImportOptions;
use lohuwika_spice::netlist::{step_sweep, tolerances_with_parts, FlatNetlist, Toleranced};
use serde_json::{json, Value};

use super::watch::Bytes;
use crate::live::Live;
use crate::ratings_cmd::Ratings;
use crate::record_cmd::{self, Choice, Record};
use crate::step_cmd::{self, Method, Reuse, Runs, Vary};
use crate::{boards, parts_cmd, table_file, usage_error, EXIT_INPUT};

/// One state of the board.
pub(super) struct Job {
    pub rev: u64,
    pub bytes: Bytes,
    /// Set when nobody wants the results any more.
    pub cancel: Arc<AtomicBool>,
}

impl Job {
    pub(super) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// A result of a job.
pub(super) enum Found {
    /// The file is no board. Why.
    NoBoard(String),
    Check(&'static str, Checked),
    /// A finished line, only without its `board_rev`.
    Line(Value),
    /// The last one of every job that was not cancelled.
    Done,
}

/// What runs for every state.
pub(super) struct Task {
    pub board: PathBuf,
    pub config: Config,
    pub checks: Vec<&'static str>,
    pub monte: Option<Monte>,
}

/// The Monte Carlo analysis.
pub(super) struct Monte {
    netlist: String,
    libraries: Vec<String>,
    flat: FlatNetlist,
    tol: Toleranced,
    /// Index in `tol` for every `[[live.param]]`.
    params: Vec<usize>,
    choice: Choice,
    runs: usize,
    seed: u64,
    jobs: Option<usize>,
}

/// Options of the Monte Carlo analysis.
pub(super) struct Wanted {
    pub netlist: String,
    pub libraries: Vec<String>,
    pub runs: usize,
    pub seed: Option<u64>,
    pub jobs: Option<usize>,
}

impl Monte {
    /// Reads the netlist and checks everything that does not depend on the board; the exit code
    /// after the message of an error.
    pub(super) fn new(w: Wanted, config: &Config, err: &mut dyn Write) -> Result<Self, i32> {
        if std::fs::File::open(&w.netlist).is_err() {
            let _ = writeln!(err, "lohuwika: error: cannot read '{}'", w.netlist);
            return Err(EXIT_INPUT);
        }
        let deck = boards::read(&w.netlist);
        if !matches!(step_sweep(&deck), Ok(None)) {
            return Err(usage_error(err, "--mc cannot be used with .step"));
        }
        let library = if w.libraries.is_empty() {
            None
        } else {
            Some(parts_cmd::load(&w.libraries, err).map_err(|f| f.code)?)
        };
        let flat = ImportOptions::default().flatten(&deck, library.is_some(), &[]);
        let simulation = crate::import(&flat, library.as_ref(), &ImportOptions::default(), err)
            .map_err(|f| f.code)?;
        boards::print_notices(&simulation.board_notices, err);
        crate::temperature_notices(&simulation, err);
        if !simulation.transient {
            let text = "--mc and --wc needs a .tran analysis";
            let _ = writeln!(err, "{}: error E1063: {text}", w.netlist);
            return Err(EXIT_INPUT);
        }
        // The runs print none.
        for w in &simulation.warnings {
            let _ = writeln!(err, "{}", w.format_with("warning"));
        }
        let tol = tolerances_with_parts(&flat, library.as_ref());
        let tol = tol.map_err(|e| crate::step_refused(&e, err))?;
        let mut params = Vec::new();
        for p in &config.live {
            let name = p.element.to_ascii_lowercase();
            let Some(e) = flat.elements.iter().find(|e| e.name == name) else {
                let _ = writeln!(
                    err,
                    "error E1422: live param element '{}' not in netlist",
                    p.element
                );
                return Err(EXIT_INPUT);
            };
            let (kind, what) = match p.source {
                LiveSource::Trace(_) => ('r', "resistor"),
                LiveSource::Loop(_) => ('l', "inductor"),
            };
            let found = tol.names.iter().position(|n| *n == name);
            let Some(k) = found.filter(|_| e.kind == kind) else {
                let _ = writeln!(
                    err,
                    "error E1423: live param element '{}' is no {what} with a plain value, as \
                     '{}' needs",
                    p.element, p.source
                );
                return Err(EXIT_INPUT);
            };
            params.push(k);
        }
        // Row by row without a waveform, or all rows when a measurement needs them.
        let streams = record_cmd::streams(&simulation, &mut std::io::sink());
        let record = if streams { Record::None } else { Record::All };
        let seed = w.seed.unwrap_or_else(|| {
            let s = step_cmd::new_seed();
            let _ = writeln!(err, "notice: seed {s}");
            s
        });
        Ok(Self {
            netlist: w.netlist,
            libraries: w.libraries,
            flat,
            tol,
            params,
            choice: Choice {
                record,
                ..Choice::default()
            },
            runs: w.runs,
            seed,
            jobs: w.jobs,
        })
    }

    /// The values of the layout, then the runs.
    fn run(&self, job: &Job, board: &Board, config: &Config, send: &mut dyn FnMut(Found)) {
        let mut tol = self.tol.clone();
        let mut params = Vec::new();
        for (p, &k) in config.live.iter().zip(&self.params) {
            if job.cancelled() {
                return;
            }
            let found = value(board, config, &p.source, &|| job.cancelled())
                .and_then(|v| positive(v, &p.source));
            let mut row = json!({
                "element": self.tol.names[k],
                "source": p.source.to_string(),
                "value": found.as_ref().ok(),
            });
            match found {
                Ok(v) => tol.nominal[k] = v,
                // The run goes on with the value of the netlist, and the line says so.
                Err(e) => {
                    row["netlist_value"] = tol.nominal[k].into();
                    row["code"] = e.code.into();
                    row["text"] = e.message.into();
                }
            }
            params.push(row);
        }
        if !params.is_empty() {
            send(Found::Line(json!({"kind": "params", "params": params})));
        }
        let runs = Runs {
            netlist: &self.netlist,
            vary: Vary::Elements {
                flat: &self.flat,
                tol: &tol,
                method: Method::MonteCarlo(self.runs, self.seed),
            },
            opt: &ImportOptions::default(),
            max_steps: None,
            libraries: &self.libraries,
            save: &[],
            output: "",
            format: table_file::Format::Csv,
            choice: self.choice,
            jobs: self.jobs,
            threads: None,
            max_ram: None,
            ratings: Ratings::Off,
            timing: false,
            reuse: Reuse::default(),
            cancel: Some(&job.cancel),
        };
        let nowhere = &mut std::io::sink();
        let mut relay = |line| send(Found::Line(line));
        let mut live = Live::relay(&mut relay);
        let ran = step_cmd::run_into(&runs, &mut live, nowhere);
        if live.ran() {
            live.finish(nowhere);
            return;
        }
        // Not one run, for example a library that is gone.
        if let Some((code, text)) = ran.errors.first() {
            send(Found::Line(error(code, text)));
        }
    }
}

/// An element needs a value above 0.
fn positive(v: f64, source: &LiveSource) -> Result<f64, LayoutError> {
    if v > 0.0 && v.is_finite() {
        return Ok(v);
    }
    let what = format!("'{source}' gives no value above 0");
    Err(LayoutError::input("E1424", what))
}

fn error(code: &str, text: &str) -> Value {
    json!({"kind": "error", "code": code, "text": text})
}

impl Task {
    /// Everything for `job`; ends early when it is cancelled.
    pub(super) fn run(&self, job: &Job, send: &mut dyn FnMut(Found)) {
        self.analyse(job, send);
        if !job.cancelled() {
            send(Found::Done);
        }
    }

    fn analyse(&self, job: &Job, send: &mut dyn FnMut(Found)) {
        if job.cancelled() {
            return;
        }
        let board = match board::parse(&job.bytes, &self.board) {
            Ok(b) => b,
            Err(e) => return send(Found::NoBoard(e.to_string())),
        };
        // A part of the config can be gone since the last state.
        if let Err(e) = self.config.check_names(&board) {
            return send(Found::Line(error(e.code, &e.message)));
        }
        for name in &self.checks {
            if job.cancelled() {
                return;
            }
            send(match check(&board, &self.config, name) {
                Ok(c) => Found::Check(name, c),
                Err(e) => {
                    let mut line = error(e.code, &e.message);
                    line["check"] = (*name).into();
                    Found::Line(line)
                }
            });
        }
        if let Some(monte) = self.monte.as_ref().filter(|_| !job.cancelled()) {
            monte.run(job, &board, &self.config, send);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// LoHuWiKa#373 R1: no element gets a value of 0, below 0 or without an end.
    #[test]
    fn t373_only_values_above_0_count() {
        let source = LiveSource::Loop("a".to_owned());
        assert_eq!(positive(1e-9, &source), Ok(1e-9));
        assert_eq!(positive(f64::MIN_POSITIVE, &source), Ok(f64::MIN_POSITIVE));
        for v in [0.0, -0.0, -1e-9, f64::INFINITY, f64::NAN] {
            let e = positive(v, &source).expect_err("refused");
            let want = "error E1424: 'loop:a' gives no value above 0";
            assert_eq!((e.to_string().as_str(), e.exit), (want, 1), "{v}");
        }
    }
}
