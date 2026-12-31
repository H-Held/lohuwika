// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Small-signal analysis of `lohuwika run` (`.ac`, LoHuWiKa#065) and loop gain (`.loop`,
//! LoHuWiKa#239). Formats: `docs/api/ac-analysis.md`, `docs/api/loop-gain.md`.

use std::fs::File;
use std::io::{BufWriter, Write};

use lohuwika_core::sim::circuit::{AcError, Linear, LoopMargins, Margin};
use lohuwika_math::complex::Complex;
use lohuwika_spice::import::{AcSweep, LoopProbe, Simulation};

use crate::csv::{push_g, push_g10};
use crate::record_cmd::{Choice, Kept, Record};
use crate::{measure_cmd, op_cmd, table_file, RunOutcome};

/// Code of a device without a small-signal model.
const NO_MODEL: &str = "E1161";
/// Code of a frequency without a solution.
const SINGULAR: &str = "E1162";
/// Code and text of a wrong `--ac-format`.
pub(crate) const BAD_FORMAT: (&str, &str) = ("E1163", "--ac-format must be db or ri");
/// Significant digits: `re`, `im` and the magnitude agree to 1e-9 also at -100 dB.
const DIGITS: i32 = 12;

/// `--ac-format`: the two columns of a signal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Format {
    /// `mag_db(...)`, `phase_deg(...)`.
    #[default]
    Db,
    /// `re(...)`, `im(...)`.
    Ri,
}

impl Format {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "db" => Some(Self::Db),
            "ri" => Some(Self::Ri),
            _ => None,
        }
    }

    const fn names(self) -> [&'static str; 2] {
        match self {
            Self::Db => ["mag_db", "phase_deg"],
            Self::Ri => ["re", "im"],
        }
    }

    fn values(self, z: Complex) -> [f64; 2] {
        match self {
            Self::Db => [z.db(), z.degrees()],
            Self::Ri => [z.re, z.im],
        }
    }
}

/// The first option that a netlist with `.ac` refuses.
pub(crate) fn conflict(output: &table_file::Output, choice: Choice) -> Option<&'static str> {
    let given = [
        (output.format == crate::Format::Binary, "--format bin"),
        (output.thin.is_some(), "--thin"),
        (choice.record == Record::Checks, "--record checks"),
        (choice.record.failed_only(), "--record on-fail"),
    ];
    crate::record_cmd::conflict(&given)
}

/// What the analysis needs besides the simulation.
pub(crate) struct Analysis<'a> {
    pub netlist: &'a str,
    /// `--save`.
    pub save: &'a [String],
    pub choice: Choice,
    pub format: Format,
    /// `-o`; empty: standard output.
    pub output: &'a str,
}

/// CSV row by row; the file and the header come with the first row.
struct Table<'a> {
    what: &'a Analysis<'a>,
    kept: Kept,
    file: Option<BufWriter<File>>,
    started: bool,
    failed: bool,
}

impl<'a> Table<'a> {
    fn new(what: &'a Analysis<'a>, kept: Kept) -> Self {
        Self {
            what,
            kept,
            file: None,
            started: false,
            failed: false,
        }
    }

    fn header(&self) -> String {
        let mut line = "freq_hz".to_owned();
        for name in self.kept.head.iter().skip(1) {
            // `v(out)` is the net `out`; currents and signals of parts keep their name.
            let net = name.strip_prefix("v(").and_then(|n| n.strip_suffix(')'));
            for part in self.what.format.names() {
                line.push_str(&format!(",{part}({})", net.unwrap_or(name)));
            }
        }
        line.push('\n');
        line
    }

    fn row(&mut self, hz: f64, x: &[Complex], out: &mut dyn Write) {
        if self.failed || self.what.choice.record == Record::None {
            return;
        }
        let mut line = String::new();
        if !self.started {
            self.started = true;
            line = self.header();
            if !self.what.output.is_empty() {
                match File::create(self.what.output) {
                    Ok(f) => self.file = Some(BufWriter::new(f)),
                    Err(_) => {
                        self.failed = true;
                        return;
                    }
                }
            }
        }
        push_g(&mut line, hz, DIGITS);
        // The first column is the frequency. Solver column 0, the time, stands for a net that a
        // part shorts to ground: its signal is 0 (LoHuWiKa#311).
        for &k in self.kept.columns.iter().skip(1) {
            let z = k.checked_sub(1).map_or(Complex::ZERO, |k| x[k]);
            for v in self.what.format.values(z) {
                line.push(',');
                // No negative zero.
                push_g(&mut line, v + 0.0, DIGITS);
            }
        }
        line.push('\n');
        match &mut self.file {
            Some(f) => self.failed = f.write_all(line.as_bytes()).is_err(),
            // Like the transient, a failing standard output is not checked.
            None => drop(out.write_all(line.as_bytes())),
        }
    }

    /// Whether everything is written.
    fn finish(mut self) -> bool {
        let flushed = self.file.as_mut().map_or(true, |f| f.flush().is_ok());
        flushed && !self.failed
    }
}

/// Print why there is no (complete) result.
fn failure(e: AcError, netlist: &str, simulation: &Simulation, err: &mut dyn Write) -> RunOutcome {
    failure_of(".ac", e, netlist, simulation, err)
}

/// As [`failure`], for the line `analysis` of the netlist.
pub(crate) fn failure_of(
    analysis: &str,
    e: AcError,
    netlist: &str,
    simulation: &Simulation,
    err: &mut dyn Write,
) -> RunOutcome {
    let number = |v: f64| {
        let mut s = String::new();
        push_g10(&mut s, v);
        s
    };
    let (code, text) = match e {
        AcError::NotConverged { residual, at } => (
            op_cmd::NOT_CONVERGED,
            format!(
                "operating point did not converge (largest update {} at node {at})",
                number(residual)
            ),
        ),
        AcError::NoModel { device, model } => {
            let own = simulation.element_of(device);
            // The model of the netlist, if the engine only knows the kind of the device.
            let (element, name) = own.unwrap_or(("?", &model));
            let model = if simulation.circuit.small_signal_name(device).is_some() {
                &model
            } else {
                name
            };
            let text =
                format!("{analysis}: element {element} (model {model}) has no small-signal model");
            (NO_MODEL, text)
        }
        AcError::Singular { hz } => (
            SINGULAR,
            format!("{analysis}: singular matrix at {} Hz", number(hz)),
        ),
        AcError::Other(e) => return crate::simulation_failed(err, netlist, &e),
    };
    let _ = writeln!(err, "{netlist}: error {code}: {text}");
    RunOutcome::error(code, text)
}

/// The two lines with the margins, and a notice when the probe looks turned around.
fn margin_lines(m: &LoopMargins, probe: &str) -> String {
    let line = |name: &str, unit: &str, margin: Option<Margin>, choice: &str| {
        let Some(m) = margin else {
            return format!("{name} margin: none\n");
        };
        let mut text = format!("{name} margin: ");
        push_g(&mut text, m.value + 0.0, 6);
        text.push_str(&format!(" {unit} at "));
        push_g(&mut text, m.hz, 6);
        text.push_str(" Hz");
        if m.crossings > 1 {
            text.push_str(&format!(" ({choice} of {} crossings)", m.crossings));
        }
        text.push('\n');
        text
    };
    let mut text = line("phase", "deg", m.phase, "smallest");
    text += &line("gain", "dB", m.gain, "closest to 0 dB");
    if m.reversed {
        text += &format!(
            "notice: .loop: the signal seems to run from the second to the first node of {probe}: \
             exchange its nodes\n"
        );
    }
    text
}

/// CSV of the loop gain, then the margins.
fn run_loop(
    what: &Analysis,
    simulation: &Simulation,
    (linear, ac, probe): (&Linear, &AcSweep, &LoopProbe),
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let kept = Kept {
        head: ["freq_hz", "loop"].map(str::to_owned).to_vec(),
        columns: vec![0, 1],
        shown: vec![0, 1],
        window: None,
    };
    crate::print_notices(err, "", &linear.notices());
    let mut table = Table::new(what, kept);
    let solved = linear.loop_gain(probe.device, &ac.frequencies, &mut |hz, t| {
        table.row(hz, &[t], out);
    });
    if !table.finish() {
        return crate::cannot_write(err, what.output);
    }
    match solved {
        Ok(margins) => {
            let _ = err.write_all(margin_lines(&margins, &probe.name).as_bytes());
            RunOutcome::good()
        }
        Err(e) => failure(e, what.netlist, simulation, err),
    }
}

/// Run the analysis `ac`: CSV of all frequencies up to the first without a solution, then the
/// measurements.
pub(crate) fn run(
    what: &Analysis,
    simulation: &Simulation,
    ac: &AcSweep,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let linear = || simulation.circuit.small_signal(&simulation.settings);
    if let Some(probe) = &ac.probe {
        return match linear() {
            Ok(l) => run_loop(what, simulation, (&l, ac, probe), out, err),
            Err(e) => failure(e, what.netlist, simulation, err),
        };
    }
    let kept = match what.choice.kept(simulation, what.save, None) {
        Ok(k) => k,
        Err((code, text)) => {
            let _ = writeln!(err, "{text}");
            return RunOutcome::error(&code, text);
        }
    };
    let linear = match linear() {
        Ok(l) => l,
        Err(e) => return failure(e, what.netlist, simulation, err),
    };
    crate::print_notices(err, "", &linear.notices());
    let mut table = Table::new(what, kept);
    // Only the measurements need all points at once.
    let mut rows: Vec<Vec<Complex>> = Vec::new();
    let solved = linear.sweep(&ac.stimulus, &ac.frequencies, &mut |hz, x| {
        table.row(hz, x, out);
        if !simulation.measures.is_empty() {
            rows.push(x.to_vec());
        }
    });
    if !table.finish() {
        return crate::cannot_write(err, what.output);
    }
    if let Err(e) = solved {
        return failure(e, what.netlist, simulation, err);
    }
    let nodes = simulation.circuit.node_names().len() - 1;
    let outcomes = ac.evaluate(&simulation.measures, &rows, nodes);
    let (code, outcomes) = measure_cmd::report_outcomes(outcomes, err);
    RunOutcome {
        code,
        errors: measure_cmd::errors(code, &outcomes),
        outcomes,
        ..RunOutcome::good()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_spice::import::{build_simulation, ImportOptions};
    use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};

    /// The simulation of a netlist whose last element is a test model.
    fn simulation(text: &str) -> (Simulation, AcSweep) {
        let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
        let flat = flatten(&deck, &FlattenOptions::default());
        let mut s = build_simulation(&flat, &ImportOptions::default()).expect("netlist");
        let ac = s.ac.take().expect(".ac");
        (s, ac)
    }

    fn analyse(s: &Simulation, ac: &AcSweep) -> (RunOutcome, String, String) {
        let what = Analysis {
            netlist: "t.cir",
            save: &[],
            choice: Choice::default(),
            format: Format::Ri,
            output: "",
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = run(&what, s, ac, &mut out, &mut err);
        let text = |b| String::from_utf8(b).expect("UTF-8");
        (outcome, text(out), text(err))
    }

    const DIVIDER: &str = "t\nV1 in 0 ac 2\nR1 in out 1k\nRtest out 0 1k\n.ac lin 3 50 150\n";

    #[test]
    fn c8_a_device_without_a_model_is_named() {
        let (mut s, ac) = simulation(DIVIDER);
        s.circuit.no_small_signal("opaque").expect("last device");
        let (outcome, out, err) = analyse(&s, &ac);
        let text = ".ac: element rtest (model opaque) has no small-signal model";
        assert_eq!((outcome.code, out.as_str()), (1, ""));
        assert_eq!(err, format!("t.cir: error E1161: {text}\n"));
        assert_eq!(outcome.errors, [("E1161".to_owned(), text.to_owned())]);
    }

    #[test]
    fn c9_a_singular_frequency_ends_the_table() {
        let (mut s, ac) = simulation(DIVIDER);
        // Cancels R1 at 100 Hz.
        let y = |hz: f64| {
            Complex::from(if (hz - 100.0).abs() < 1e-6 {
                -1e-3
            } else {
                1e-3
            })
        };
        s.circuit
            .small_signal_admittance(Box::new(y))
            .expect("last device");
        let (outcome, out, err) = analyse(&s, &ac);
        assert_eq!(outcome.code, 1);
        assert_eq!(err, "t.cir: error E1162: .ac: singular matrix at 100 Hz\n");
        assert_eq!(
            out,
            "freq_hz,re(in),im(in),re(out),im(out),re(i(v1)),im(i(v1))\n50,2,0,1,0,-0.001,0\n"
        );
        // The same model without the singular frequency gives all rows.
        let (mut s, ac) = simulation(DIVIDER);
        s.circuit
            .small_signal_admittance(Box::new(|_| Complex::from(1e-3)))
            .expect("last device");
        let (outcome, out, _) = analyse(&s, &ac);
        assert_eq!((outcome.code, out.lines().count()), (0, 4));
    }

    #[test]
    fn margins_name_the_chosen_one_of_several_crossings() {
        let margin = |value, hz, crossings| {
            Some(Margin {
                value,
                hz,
                crossings,
            })
        };
        let m = LoopMargins {
            phase: margin(45.0, 1000.0, 2),
            gain: margin(12.5, 5000.0, 1),
            reversed: false,
        };
        assert_eq!(
            margin_lines(&m, "vp"),
            "phase margin: 45 deg at 1000 Hz (smallest of 2 crossings)\n\
             gain margin: 12.5 dB at 5000 Hz\n"
        );
        let none = LoopMargins {
            reversed: true,
            ..LoopMargins::default()
        };
        let text = margin_lines(&none, "vp");
        assert!(text.starts_with("phase margin: none\ngain margin: none\n"));
        assert!(
            text.ends_with("first node of vp: exchange its nodes\n"),
            "{text}"
        );
    }

    #[test]
    fn the_format_is_db_or_ri() {
        assert_eq!(Format::parse("db"), Some(Format::Db));
        assert_eq!(Format::parse("ri"), Some(Format::Ri));
        for bad in ["", "DB", "mag"] {
            assert_eq!(Format::parse(bad), None, "{bad}");
        }
    }
}
