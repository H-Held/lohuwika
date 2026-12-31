// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Noise analysis of `lohuwika run` (`.noise`, LoHuWiKa#066). Format:
//! `docs/api/noise-analysis.md`.

use std::fs::File;
use std::io::{BufWriter, Write};

use lohuwika_core::sim::circuit::NoisePoint;
use lohuwika_spice::import::{NoiseSweep, Simulation};

use crate::csv::{push_g, text_g};
use crate::record_cmd::{Choice, Record};
use crate::{ac_cmd, table_file, RunOutcome};

/// Significant digits, as in the table of `.ac`.
const DIGITS: i32 = 12;

/// The first option that a netlist with `.noise` refuses.
pub(crate) fn conflict(
    output: &table_file::Output,
    choice: Choice,
    save: &[String],
) -> Option<&'static str> {
    let given = [(!save.is_empty(), "--save")];
    crate::record_cmd::conflict(&given).or_else(|| ac_cmd::conflict(output, choice))
}

/// What the analysis needs besides the simulation.
pub(crate) struct Analysis<'a> {
    pub netlist: &'a str,
    pub choice: Choice,
    /// `--noise-detail`.
    pub detail: bool,
    /// `-o`; empty: standard output.
    pub output: &'a str,
}

/// Elements with a noise, in the order of the netlist, and the element of every device in
/// `devices`.
fn elements<'a>(simulation: &'a Simulation, devices: &[usize]) -> (Vec<&'a str>, Vec<usize>) {
    let mut names: Vec<&str> = Vec::new();
    let of = devices.iter().map(|&device| {
        let name = simulation.element_of(device).map_or("?", |e| e.0);
        // The devices of one element follow each other.
        if names.last() != Some(&name) {
            names.push(name);
        }
        names.len() - 1
    });
    let of = of.collect();
    (names, of)
}

/// Run the analysis `noise`: CSV of all frequencies up to the first without a solution, then the
/// noise over the whole range.
pub(crate) fn run(
    what: &Analysis,
    simulation: &Simulation,
    noise: &NoiseSweep,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let failure =
        |e, err: &mut dyn Write| ac_cmd::failure_of(".noise", e, what.netlist, simulation, err);
    let linear = match simulation.circuit.small_signal(&simulation.settings) {
        Ok(l) => l,
        Err(e) => return failure(e, err),
    };
    crate::print_notices(err, "", &linear.notices());
    let mut file;
    let sink: Option<&mut dyn Write> = if what.choice.record == Record::None {
        None
    } else if what.output.is_empty() {
        Some(out)
    } else {
        match File::create(what.output) {
            Ok(f) => {
                file = BufWriter::new(f);
                Some(&mut file)
            }
            Err(_) => return crate::cannot_write(err, what.output),
        }
    };
    let (names, element) = elements(simulation, &linear.noisy_devices());
    let mut line = "freq_hz,onoise_v_per_rthz,inoise_v_per_rthz".to_owned();
    if what.detail {
        for name in &names {
            line.push_str(&format!(",onoise_v_per_rthz({name})"));
        }
    }
    line.push('\n');
    let mut table = Table {
        sink,
        checked: !what.output.is_empty(),
        failed: false,
    };
    table.write(&line);
    let mut parts = vec![0.0; names.len()];
    // First frequency without a gain, and their number.
    let mut blind: Option<(f64, usize)> = None;
    let solved = linear.noise(&noise.setup, &noise.frequencies, &mut |p: &NoisePoint<
        '_,
    >| {
        if p.gain == 0.0 {
            blind = Some(blind.map_or((p.hz, 1), |(hz, n)| (hz, n + 1)));
        }
        line.clear();
        push_g(&mut line, p.hz, DIGITS);
        let mut add = |v: f64| {
            line.push(',');
            push_g(&mut line, v, DIGITS);
        };
        add(p.at_output());
        add(p.at_input());
        if what.detail {
            parts.fill(0.0);
            for (&k, v) in element.iter().zip(p.parts) {
                parts[k] += v;
            }
            parts.iter().for_each(|v| add(v.sqrt()));
        }
        line.push('\n');
        table.write(&line);
    });
    if !table.finish() {
        return crate::cannot_write(err, what.output);
    }
    let rms = match solved {
        Ok(rms) => rms,
        Err(e) => return failure(e, err),
    };
    let short = |v| text_g(v, 6);
    if let Some((hz, count)) = blind {
        let _ = writeln!(
            err,
            "notice: .noise: no gain from {} to the output at {count} of {} frequencies, first at \
             {} Hz: inoise is inf there",
            noise.input,
            noise.frequencies.len(),
            short(hz)
        );
    }
    let ends = [noise.frequencies.first(), noise.frequencies.last()];
    let [from, to] = ends.map(|f| short(f.copied().unwrap_or(0.0)));
    let _ = writeln!(
        err,
        "integrated output noise: {} V rms from {from} Hz to {to} Hz",
        short(rms)
    );
    RunOutcome::good()
}

/// Where the rows go.
struct Table<'a> {
    sink: Option<&'a mut dyn Write>,
    /// Errors count: a failing standard output is not checked, as with the transient.
    checked: bool,
    failed: bool,
}

impl Table<'_> {
    fn write(&mut self, text: &str) {
        if let Some(sink) = &mut self.sink {
            self.failed |= sink.write_all(text.as_bytes()).is_err();
        }
    }

    /// Whether everything is written.
    fn finish(mut self) -> bool {
        if let Some(sink) = &mut self.sink {
            self.failed |= sink.flush().is_err();
        }
        !(self.checked && self.failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_math::complex::Complex;
    use lohuwika_spice::import::{build_simulation, ImportOptions};
    use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};

    /// 1 kOhm to ground, and between the input and the output an admittance that depends on the
    /// frequency.
    fn analyse(form: fn(f64) -> f64) -> (i32, String, String) {
        let text = "t\nV1 in 0 0\nR1 out 0 1k\nRtest in out 1k\n.noise v(out) V1 lin 3 50 150\n";
        let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
        let flat = flatten(&deck, &FlattenOptions::default());
        let mut s = build_simulation(&flat, &ImportOptions::default()).expect("netlist");
        let noise = s.noise.take().expect(".noise");
        s.circuit
            .small_signal_admittance(Box::new(move |hz| Complex::from(form(hz))))
            .expect("last device");
        let what = Analysis {
            netlist: "t.cir",
            choice: Choice::default(),
            detail: false,
            output: "",
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = run(&what, &s, &noise, &mut out, &mut err);
        let text = |b| String::from_utf8(b).expect("UTF-8");
        (outcome.code, text(out), text(err))
    }

    #[test]
    fn c6_no_gain_at_one_frequency() {
        let (code, out, err) = analyse(|hz| if hz == 100.0 { 0.0 } else { 1e-3 });
        assert_eq!(code, 0);
        let input: Vec<&str> = out
            .lines()
            .map(|l| l.rsplit(',').next().expect("column"))
            .collect();
        assert_eq!(input.len(), 4);
        assert_eq!(input[2], "inf");
        assert!(
            input[1].starts_with("5.75") && input[1] == input[3],
            "{out}"
        );
        let notice = "notice: .noise: no gain from v1 to the output at 1 of 3 frequencies, first \
                      at 100 Hz: inoise is inf there\n";
        assert!(err.starts_with(notice), "{err}");
        // With a gain everywhere: no notice.
        let (_, _, err) = analyse(|_| 1e-3);
        assert!(err.starts_with("integrated output noise: "), "{err}");
    }

    #[test]
    fn a_singular_frequency_ends_the_table() {
        let (code, out, err) = analyse(|hz| if hz == 100.0 { -1e-3 } else { 1e-3 });
        assert_eq!((code, out.lines().count()), (1, 2));
        assert_eq!(
            err,
            "t.cir: error E1162: .noise: singular matrix at 100 Hz\n"
        );
    }

    #[test]
    fn a_write_error_counts_only_for_a_file() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        for (checked, written) in [(true, false), (false, true)] {
            let mut sink = Full;
            let mut table = Table {
                sink: Some(&mut sink),
                checked,
                failed: false,
            };
            table.write("x\n");
            assert_eq!(table.finish(), written, "checked {checked}");
        }
    }
}
