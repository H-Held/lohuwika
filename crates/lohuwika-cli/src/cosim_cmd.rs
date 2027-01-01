// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --cosim <file.toml> [--events <file>]` (LoHuWiKa#057): co-simulation with
//! firmware endpoints, `docs/api/cosim.md`.

use std::fs::File;
use std::io::{BufWriter, Write};

use lohuwika_core::sim::circuit::SimResult;
use lohuwika_cosim::config::Config;
use lohuwika_cosim::run::Times;
use lohuwika_spice::import::Simulation;
use lohuwika_spice::parts::power::{PowerEvent, PowerRun};

use crate::power_cmd::Follow;
use crate::report;
use crate::RunOutcome;

#[cfg(test)]
#[path = "../../lohuwika-cosim/tests/support/fake.rs"]
mod fake;

/// Outcome of a co-simulation run for `simulate`.
pub(crate) enum Ran {
    /// Run to the end, with the parts of its time.
    Done(SimResult, Times),
    /// Stopped before it started (no CSV).
    Failed(RunOutcome),
    /// Stopped during the run: CSV up to `at`, then `# stopped at <at> s`.
    Stopped {
        result: SimResult,
        at: f64,
        failed: RunOutcome,
    },
}

/// Print `error <code>: <text>` (E1013 as the normal simulation failure).
fn print_error(err: &mut dyn Write, netlist: &str, code: &str, text: &str) {
    if code == "E1013" {
        let _ = writeln!(err, "{netlist}: error: {text}");
    } else {
        let _ = writeln!(err, "lohuwika: error {code}: {text}");
    }
}

/// Outcome for the run report (E1013 as the normal simulation failure).
fn outcome_of(code: &'static str, text: String) -> RunOutcome {
    let code = if code == "E1013" { report::RUN } else { code };
    RunOutcome::error(code, text)
}

fn failed(err: &mut dyn Write, netlist: &str, code: &'static str, text: String) -> Ran {
    print_error(err, netlist, code, &text);
    Ran::Failed(outcome_of(code, text))
}

/// Read the config, run the co-simulation of `sim`, write the events file if given. `power`:
/// power states from a stimulus file.
pub(crate) fn run(
    netlist: &str,
    sim: &mut Simulation,
    cosim: &crate::Cosim,
    power: &[PowerEvent],
    err: &mut dyn Write,
) -> Ran {
    let (config, events) = (cosim.config.as_str(), cosim.events.as_str());
    let text = match std::fs::read_to_string(config) {
        Ok(t) => t,
        Err(e) => return failed(err, netlist, "E1027", format!("{config}: cannot read: {e}")),
    };
    let cfg = match lohuwika_cosim::config::parse(&text) {
        Ok(c) => c,
        Err(e) => {
            return failed(
                err,
                netlist,
                "E1027",
                format!("{config}:{}:{}: {}", e.line, e.col, e.message),
            )
        }
    };
    let mut sink = None;
    if !events.is_empty() {
        match File::create(events) {
            Ok(f) => sink = Some(BufWriter::new(f)),
            Err(e) => return failed(err, netlist, "E1027", cannot_write_events(events, &e)),
        }
    }
    let sink = sink.as_mut().map(|w| w as &mut dyn Write);
    run_with(netlist, sim, (&cfg, power), events, sink, err)
}

fn cannot_write_events(events: &str, e: &std::io::Error) -> String {
    format!("cannot write events file {events}: {e}")
}

/// [`run`] with the parsed config and the open events file `sink` (named `events`).
fn run_with(
    netlist: &str,
    sim: &mut Simulation,
    (cfg, power): (&Config, &[PowerEvent]),
    events: &str,
    sink: Option<&mut dyn Write>,
    err: &mut dyn Write,
) -> Ran {
    let version = lohuwika_core::version::version();
    let mut follow = Follow {
        run: PowerRun {
            parts: &mut sim.power,
            events: power,
            notices: Vec::new(),
        },
        stop: sim.settings.stop,
    };
    let outcome = lohuwika_cosim::run::run_with_power(
        &mut sim.circuit,
        &sim.settings,
        cfg,
        version,
        sink,
        Some(&mut follow),
    );
    // Notices of the stimulus file; those of messages are in the outcome too.
    let from_file = follow.run.notices;
    let from_file = from_file.iter().filter(|n| !outcome.notices.contains(n));
    for n in from_file.chain(&outcome.notices) {
        let _ = writeln!(err, "lohuwika: notice: {n}");
    }
    crate::print_warnings(err, "", &outcome.result.warning);
    let lost = outcome
        .events_error
        .map(|e| cannot_write_events(events, &e));
    let Some(e) = outcome.error else {
        return match lost {
            Some(text) => failed(err, netlist, "E1027", text),
            None => Ran::Done(outcome.result, outcome.times),
        };
    };
    print_error(err, netlist, e.code, &e.text);
    let mut fail = outcome_of(e.code, e.text.clone());
    if let Some(text) = lost {
        print_error(err, netlist, "E1027", &text);
        fail.errors.push(("E1027".to_owned(), text));
    }
    match outcome.stopped_at {
        Some(at) if e.keeps_samples() => Ran::Stopped {
            result: outcome.result,
            at,
            failed: fail,
        },
        _ => Ran::Failed(fail),
    }
}

/// Write errors of the events file with an injected writer, on every system
/// (LoHuWiKa#146; with `/dev/full`: `tests/cosim.rs`).
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::io;

    use lohuwika_spice::import::{build_simulation, ImportOptions};
    use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
    use serde_json::json;

    use super::fake::{Fake, Record, Script};
    use super::*;

    const FULL: &str = "cannot write events file ev.jsonl: disk full";

    /// Takes `room` bytes, then every write fails.
    struct Disk {
        room: usize,
        data: Vec<u8>,
        failed: usize,
    }

    impl Disk {
        fn new(room: usize) -> Self {
            Self {
                room,
                data: Vec::new(),
                failed: 0,
            }
        }
    }

    impl Write for Disk {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let n = buf.len().min(self.room - self.data.len());
            if n == 0 && !buf.is_empty() {
                self.failed += 1;
                return Err(io::Error::other("disk full"));
            }
            self.data.extend_from_slice(&buf[..n]);
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Three edges, 100 us apart.
    fn edges() -> Script {
        Script {
            outputs: (1..=3_u64)
                .map(
                    |k| json!({"type": "edge", "t": k * 100_000_000, "pin": "LED", "level": k % 2}),
                )
                .collect(),
            ..Script::default()
        }
    }

    fn line(k: u64) -> String {
        format!(
            "{{\"endpoint\":\"u1\",\"kind\":\"edge\",\"pin\":\"LED\",\"t\":0.000{k},\"value\":{}}}\n",
            k % 2
        )
    }

    /// Run 400 us against `script` with the events sink `sink`: outcome, standard error,
    /// what the endpoint saw.
    fn run_to(sink: &mut dyn Write, script: Script) -> (Ran, String, Record) {
        let cir = "* rc\nR1 pin a 1k\nC1 a 0 1n\n.tran 10u 400u\n.end\n";
        let deck = read_spice_text(cir, "", "c.cir", &ReadOptions::default());
        let flat = flatten(&deck, &FlattenOptions::default());
        let mut sim = build_simulation(&flat, &ImportOptions::default()).unwrap();
        let fake = Fake::start(script);
        let cfg = lohuwika_cosim::config::parse(&format!(
            "[[endpoint]]\nname = \"u1\"\naddress = \"{}\"\nencoding = \"json\"\n\
             [[endpoint.pin]]\npin = \"LED\"\nnet = \"pin\"\nmode = \"out\"\n\
             v_high = 3.3\nv_low = 0.0\nr_out = 25.0\n",
            fake.address()
        ))
        .unwrap();
        let mut err = Vec::new();
        let ran = run_with(
            "c.cir",
            &mut sim,
            (&cfg, &[]),
            "ev.jsonl",
            Some(sink),
            &mut err,
        );
        (ran, String::from_utf8(err).unwrap(), fake.finish())
    }

    fn assert_lost(what: &str, ran: &Ran, err: &str, rec: &Record) {
        let Ran::Failed(f) = ran else {
            panic!("{what}: no failure");
        };
        assert_eq!(f.code, 1, "{what}");
        assert_eq!(f.errors, [("E1027".to_owned(), FULL.to_owned())], "{what}");
        assert_eq!(err, format!("lohuwika: error E1027: {FULL}\n"), "{what}");
        // The run goes on to its end, the endpoint gets `bye`.
        assert_eq!(
            rec.of_type("advance").last().unwrap()["until"],
            400_000_000,
            "{what}"
        );
        assert_eq!(
            rec.received.last().unwrap(),
            &json!({"type": "bye", "reason": "done"}),
            "{what}"
        );
    }

    #[test]
    fn write_error_during_the_run_is_reported_once() {
        let mut disk = Disk::new(line(1).len() + 5);
        let (ran, err, rec) = run_to(&mut disk, edges());
        assert_lost("second line", &ran, &err, &rec);
        assert_eq!(disk.failed, 1, "nothing is written after the error");
        assert_eq!(disk.data, (line(1) + &line(2)[..5]).as_bytes());
    }

    #[test]
    fn write_error_at_the_last_flush_is_reported() {
        let mut disk = Disk::new(0);
        let mut file = BufWriter::new(&mut disk);
        let (ran, err, rec) = run_to(&mut file, edges());
        assert_lost("flush", &ran, &err, &rec);
        assert_eq!(file.get_ref().failed, 1);
    }

    #[test]
    fn write_error_comes_after_the_error_of_the_run() {
        let mut disk = Disk::new(0);
        let text = "endpoint error: EMU012: crashed";
        let bye = json!({"type": "bye", "reason": "error", "code": "P0014", "text": text});
        let script = Script {
            bye_at: Some((350_000_000, bye)),
            ..edges()
        };
        let (ran, err, _) = run_to(&mut BufWriter::new(&mut disk), script);
        let Ran::Stopped { failed, .. } = ran else {
            panic!("CSV up to the stop is kept");
        };
        let stopped = format!("endpoint u1 stopped: P0014 {text}");
        assert_eq!(failed.code, 1);
        assert_eq!(
            failed.errors,
            [
                ("E1023".to_owned(), stopped.clone()),
                ("E1027".to_owned(), FULL.to_owned())
            ]
        );
        assert_eq!(
            err,
            format!("lohuwika: error E1023: {stopped}\nlohuwika: error E1027: {FULL}\n")
        );
    }

    #[test]
    fn events_that_fit_give_no_error() {
        let all = line(1) + &line(2) + &line(3);
        let mut disk = Disk::new(all.len());
        let (ran, err, _) = run_to(&mut BufWriter::new(&mut disk), edges());
        assert!(matches!(ran, Ran::Done(..)), "{err}");
        assert_eq!(err, "");
        assert_eq!(disk.data, all.as_bytes());
    }
}
