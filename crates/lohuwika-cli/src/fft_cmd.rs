// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Figures of the `.fft` lines on standard error and `--fft-out` (LoHuWiKa#060).

use std::io::Write;
use std::path::{Path, PathBuf};

use lohuwika_core::sim::circuit::SimResult;
use lohuwika_spice::measure::{Fft, Spectrum};

use crate::csv::{push_g, push_g10};
use crate::measure_cmd::{num, write_table};
use crate::{EXIT_INPUT, EXIT_OK};

/// Code and text of `--fft-out` without a `.fft` line.
pub(crate) const NO_FFT: (&str, &str) = ("E1032", "--fft-out needs a .fft directive");

const HEAD: [&str; 9] = [
    "signal",
    "fund_hz",
    "amplitude",
    "unit",
    "thd_%",
    "snr_db",
    "sinad_db",
    "sfdr_db",
    "enob_bit",
];

/// Notice that a run of many runs has no `.fft`; `what`: `.step`, `--mc` or `--wc`.
pub(crate) fn not_with(what: &str, err: &mut dyn Write) {
    let _ = writeln!(
        err,
        "notice: .fft is not evaluated with {what}; use .meas tran <name> thd, snr, sinad, sfdr \
         or enob"
    );
}

/// File of the `k`-th `.fft` (from 0): `out` itself, then `<stem>-2.<extension>` and so on.
pub(crate) fn file(out: &str, k: usize) -> PathBuf {
    let path = Path::new(out);
    if k == 0 {
        return path.to_owned();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let end = path
        .extension()
        .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
    path.with_file_name(format!("{stem}-{}{end}", k + 1))
}

/// CSV of one spectrum.
fn csv(s: &Spectrum) -> String {
    let mut text = String::from("freq_hz,magnitude_db,phase_deg\n");
    for b in &s.bins {
        push_g10(&mut text, b.freq_hz);
        text.push(',');
        push_g(&mut text, b.magnitude_db, 7);
        text.push(',');
        push_g(&mut text, b.phase_deg, 7);
        text.push('\n');
    }
    text
}

fn row(f: &Fft, s: &Spectrum) -> [String; 9] {
    let n = |v: f64| num(Some(v).filter(|v| v.is_finite()));
    [
        f.signal().to_owned(),
        n(s.fundamental_hz),
        n(s.amplitude),
        f.unit().to_owned(),
        n(s.thd_percent),
        n(s.snr_db),
        n(s.sinad_db),
        n(s.sfdr_db),
        n(s.enob),
    ]
}

/// Evaluate the `.fft` lines: notices, one table and the errors on `err`, the spectra to the
/// files of `out` (empty: none). Returns the exit code and the errors for the report files.
pub(crate) fn report(
    ffts: &[Fft],
    result: &SimResult,
    out: &str,
    err: &mut dyn Write,
) -> (i32, Vec<(String, String)>) {
    let mut errors = Vec::new();
    let mut rows = vec![HEAD.map(str::to_owned)];
    for (k, f) in ffts.iter().enumerate() {
        let s = match f.spectrum(result) {
            Ok(s) => s,
            Err((code, text)) => {
                let _ = writeln!(err, "error {code}: {text}");
                errors.push((code, text));
                continue;
            }
        };
        for h in &s.above_nyquist {
            let _ = writeln!(err, "notice: harmonic {h} above Nyquist, not counted");
        }
        rows.push(row(f, &s));
        if out.is_empty() {
            continue;
        }
        let path = file(out, k);
        if std::fs::write(&path, csv(&s)).is_err() {
            let text = format!("cannot write '{}'", path.display());
            let _ = writeln!(err, "lohuwika: error: {text}");
            errors.push((crate::report::RUN.to_owned(), text));
        }
    }
    if rows.len() > 1 {
        write_table(&rows, err);
    }
    let code = if errors.is_empty() {
        EXIT_OK
    } else {
        EXIT_INPUT
    };
    (code, errors)
}

#[cfg(test)]
mod tests {
    use super::file;
    use std::path::Path;

    #[test]
    fn every_spectrum_has_its_own_file() {
        for (out, k, want) in [
            ("a/f.csv", 0, "a/f.csv"),
            ("a/f.csv", 1, "a/f-2.csv"),
            ("a.b/f", 2, "a.b/f-3"),
        ] {
            assert_eq!(file(out, k), Path::new(want));
        }
    }
}
