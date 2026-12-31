// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `check --datasheet-points <csv> <part.toml>` (LoHuWiKa#038 R7): fit `r_th` and `c_th` of a fuse
//! to own points of a time-current curve. Both files are only read.

use lohuwika_libformat::diag::{Diagnostic, Diagnostics, Loc, Severity};
use lohuwika_libformat::part::def::{PartDef, RawValue};
use lohuwika_libformat::part::fuse::{fit, FuseElement, RATING, T_REF};
use lohuwika_libformat::part::{check_part_file, PartInfo};
use lohuwika_libformat::util::{display_path, fmt_g};

use crate::check::finish;
use crate::cli::{out, usage_error, Options, EXIT_OK};

const HEADER: &str = "multiple_in,t_blow_s";

/// Points of the file: multiple of the rated current, time in s. The error has its line.
fn read_points(text: &str) -> Result<Vec<(f64, f64)>, (usize, String)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines = text.lines().enumerate().map(|(k, l)| (k + 1, l.trim()));
    let mut lines = lines.filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));
    match lines.next() {
        Some((_, h)) if h.split(',').map(str::trim).eq(HEADER.split(',')) => {}
        other => {
            let line = other.map_or(0, |(k, _)| k);
            return Err((line, format!("the header must be `{HEADER}`")));
        }
    }
    let mut points = Vec::new();
    for (k, l) in lines {
        let cells: Vec<Option<f64>> = l.split(',').map(|c| c.trim().parse().ok()).collect();
        match cells[..] {
            [Some(m), Some(t)] if m > 0.0 && t > 0.0 && m < 1e6 && t < 1e12 => points.push((m, t)),
            _ => {
                let text = format!("`{l}` is not two positive numbers `{HEADER}`");
                return Err((k, text));
            }
        }
    }
    Ok(points)
}

/// Number with 5 significant digits.
fn g5(x: f64) -> String {
    fmt_g(format!("{x:.4e}").parse().unwrap_or(x))
}

/// The element of the default rating.
fn element(info: &PartInfo) -> Option<&FuseElement> {
    let fuse = info.fuse.as_ref()?;
    let def = PartDef::from_info(info)?;
    let RawValue::Number(rating) = def.param(RATING)?.default else {
        return None;
    };
    fuse.element(&info.id, rating).ok()
}

/// Fit the part file `o.paths[0]` to the points in `csv`.
pub fn cmd_points(csv: &str, o: &Options) -> i32 {
    let [path] = &o.paths[..] else {
        return usage_error("--datasheet-points needs exactly one part file");
    };
    let mut diags = Diagnostics::new();
    let shown = display_path(path);
    let info = check_part_file(path, &shown, &mut diags);
    // The own points replace the curve of the file, so a miss there does not count. Any other
    // error does.
    let counts = |d: &Diagnostic| d.severity == Severity::Error && d.code != "E0921";
    if diags.items().iter().any(counts) {
        return finish(&mut diags, 1, o);
    }
    let mut diags = Diagnostics::new();
    diags.add_source(&shown, &info.content);
    let csv_shown = display_path(csv);
    let text = match std::fs::read(csv).map(String::from_utf8) {
        Ok(Ok(text)) => text,
        Ok(Err(_)) => {
            let hint = "save the file as UTF-8";
            diags.report(
                "E0091",
                Loc::new(csv_shown, 0, 0),
                "the file is not UTF-8",
                hint,
                1,
            );
            return finish(&mut diags, 2, o);
        }
        Err(e) => {
            let text = format!("cannot read the file: {e}");
            diags.report(
                "E0090",
                Loc::new(csv_shown, 0, 0),
                text,
                "check the path",
                1,
            );
            return finish(&mut diags, 2, o);
        }
    };
    diags.add_source(&csv_shown, &text);
    let Some(start) = element(&info) else {
        let text = "--datasheet-points needs a part with `[fuse]`";
        let hint = "SPEC.md section 13.6";
        diags.report("E0005", info.id_loc.clone(), text, hint, info.id_len);
        return finish(&mut diags, 2, o);
    };
    let points = match read_points(&text) {
        Ok(p) => p,
        Err((line, text)) => {
            let hint = "one row per point: multiple of the rated current, time in s";
            diags.report("E0091", Loc::new(csv_shown, line, 1), text, hint, 1);
            return finish(&mut diags, 2, o);
        }
    };
    match fit(&info.id, start, &points) {
        Ok(e) => {
            out(&format!(
                "{}: fit of rating {} A to {} points at {} degC\nr_th = {} K/W (file: {})\nc_th = {} J/K (file: {})\nThe part file is unchanged. Put the values into the row of the rating in [[fuse.ratings]].\n",
                info.id,
                fmt_g(e.rating_a),
                points.len(),
                fmt_g(T_REF),
                g5(e.r_th),
                g5(start.r_th),
                g5(e.c_th),
                g5(start.c_th),
            ));
            EXIT_OK
        }
        Err(Some(text)) => {
            let hint = "no `r_th` and `c_th` meet all points within a factor of 2";
            diags.report("E0921", Loc::new(csv_shown, 0, 0), text, hint, 1);
            finish(&mut diags, 2, o)
        }
        Err(None) => {
            let text = "the fit needs points at two different multiples";
            let hint = "one short and one long time";
            diags.report("E0091", Loc::new(csv_shown, 0, 0), text, hint, 1);
            finish(&mut diags, 2, o)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_read_past_a_mark_comments_and_blank_lines() {
        let text = "\u{feff}# own curve\n\n multiple_in , t_blow_s\n2, 10\n# x\n10,1e-3\n";
        assert_eq!(read_points(text), Ok(vec![(2.0, 10.0), (10.0, 1e-3)]));
    }

    #[test]
    fn a_missing_header_names_its_line() {
        let why = "the header must be `multiple_in,t_blow_s`".to_owned();
        assert_eq!(read_points(""), Err((0, why.clone())));
        assert_eq!(read_points("# c\n2,10\n"), Err((2, why)));
    }

    #[test]
    fn a_row_needs_two_positive_numbers_below_the_limits() {
        // Limits: multiple below 1e6, time below 1e12 s.
        let read = |row: &str| read_points(&format!("{HEADER}\n{row}\n"));
        assert_eq!(read("999999,9e11"), Ok(vec![(999_999.0, 9e11)]));
        for bad in [
            "1e6,1", "1,1e12", "0,1", "1,0", "1", "1,2,3", "a,1", "nan,1",
        ] {
            let why = format!("`{bad}` is not two positive numbers `multiple_in,t_blow_s`");
            assert_eq!(read(bad), Err((2, why)), "{bad}");
        }
    }

    #[test]
    fn fit_results_have_5_significant_digits() {
        assert_eq!(g5(1.234_567), "1.2346");
        assert_eq!(g5(123_456.0), "123460");
    }
}
