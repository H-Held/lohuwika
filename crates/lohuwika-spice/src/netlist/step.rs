// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `.step` lines of a deck (LoHuWiKa#062): the runs of a parameter step.
//!
//! Syntax as LTspice (assumed, 2026-12-09):
//!
//! - `.step param <name> <start> <stop> <incr>`: `start`, `start + incr`, ... up to `stop`
//!   (a value up to 1e-9 of one increment past `stop` still counts);
//! - `.step param <name> list <v1> <v2> ...`;
//! - `.step dec|oct param <name> <start> <stop> <points>`: `points` per decade or octave,
//!   from `start` up to `stop`.
//!
//! Up to 3 `.step` lines. The runs are all combinations; the first line is the outer loop,
//! the last line changes fastest (assumed, 2026-12-18: reading order of the file).

use super::model::Deck;
use super::SourceLoc;
use crate::expr::parse_spice_number;

/// Most runs of one step (E1050).
pub const MAX_STEP_RUNS: u128 = 10_000;
/// Most `.step` lines.
pub const MAX_STEP_LINES: usize = 3;

/// Runs of the `.step` lines of a deck.
#[derive(Clone, Debug, PartialEq)]
pub struct StepSweep {
    /// Stepped parameters (lower case), one per `.step` line, in file order.
    pub params: Vec<String>,
    /// Values of every run, one per parameter, in run order.
    pub runs: Vec<Vec<f64>>,
    /// Location of each `.step` line.
    pub locs: Vec<SourceLoc>,
}

/// A `.step` line that cannot be run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepError {
    /// `E1050` (too many runs), `E1053` (syntax, too many lines).
    pub code: &'static str,
    /// Text after `error <code>: `.
    pub message: String,
    /// Line of the problem.
    pub loc: SourceLoc,
}

/// The `.step` lines of `deck`; `None` without any.
///
/// ```
/// use lohuwika_spice::netlist::{read_spice_text, step_sweep, ReadOptions};
/// let deck = read_spice_text("t\n.param r=1k\n.step param R 1k 3k 1k\n", ".", "x.cir",
///     &ReadOptions::default());
/// let s = step_sweep(&deck).unwrap().unwrap();
/// assert_eq!(s.params, vec!["r"]);
/// assert_eq!(s.runs, vec![vec![1000.0], vec![2000.0], vec![3000.0]]);
/// ```
///
/// # Errors
/// [`StepError`] for a line that cannot be read, a line in an include file, more than
/// [`MAX_STEP_LINES`] lines or more than [`MAX_STEP_RUNS`] runs.
pub fn step_sweep(deck: &Deck) -> Result<Option<StepSweep>, StepError> {
    let lines: Vec<_> = deck
        .lines
        .iter()
        .filter(|l| l.text.split_whitespace().next() == Some(".step"))
        .collect();
    if lines.is_empty() {
        return Ok(None);
    }
    // LoHuWiKa#207: a run would not see a step of an include file; refused as by the importer.
    if let Some(l) = lines.iter().find(|l| {
        deck.files.first().is_some_and(|top| *top != l.loc.file)
            && !super::is_project_file(&l.loc.file)
    }) {
        return Err(StepError {
            code: "E1053",
            message: ".step: only in the netlist file, not in an include".to_owned(),
            loc: l.loc.clone(),
        });
    }
    if lines.len() > MAX_STEP_LINES {
        return Err(StepError {
            code: "E1053",
            message: format!(".step: at most {MAX_STEP_LINES} .step lines"),
            loc: lines[MAX_STEP_LINES].loc.clone(),
        });
    }
    let mut params = Vec::new();
    let mut values = Vec::new();
    for l in &lines {
        let (name, v) = one_line(&l.text).map_err(|message| StepError {
            code: "E1053",
            message,
            loc: l.loc.clone(),
        })?;
        if params.contains(&name) {
            return Err(StepError {
                code: "E1053",
                message: format!(".step: parameter '{name}' stepped twice"),
                loc: l.loc.clone(),
            });
        }
        params.push(name);
        values.push(v);
    }
    // `None`: more than 10^30 (LoHuWiKa#206: the product must not wrap).
    let count = values
        .iter()
        .try_fold(1_u128, |p, v| v.0.and_then(|n| p.checked_mul(n)));
    if count.map_or(true, |n| n > MAX_STEP_RUNS) {
        let count = count.map_or_else(|| "more than 10^30".to_owned(), |n| n.to_string());
        return Err(StepError {
            code: "E1050",
            message: format!(".step gives {count} runs, limit {MAX_STEP_RUNS}"),
            loc: lines[0].loc.clone(),
        });
    }
    let mut runs = vec![Vec::new()];
    for (_, v) in &values {
        runs = runs
            .into_iter()
            .flat_map(|run: Vec<f64>| {
                v.iter().map(move |&x| {
                    let mut r = run.clone();
                    r.push(x);
                    r
                })
            })
            .collect();
    }
    Ok(Some(StepSweep {
        params,
        runs,
        locs: lines.iter().map(|l| l.loc.clone()).collect(),
    }))
}

/// Usage text of a `.step` line.
const SYNTAX: &str = ".step: expected 'param <name> <start> <stop> <incr>', \
                      'param <name> list <values>' or 'dec|oct param <name> <start> <stop> <points>'";

/// Number of values of one `.step` line; `None`: more than 10^30.
type Count = Option<u128>;

/// Parameter, number of values and the values of one `.step` line (lower case text). Past
/// [`MAX_STEP_RUNS`] values only the number is kept.
fn one_line(text: &str) -> Result<(String, (Count, Vec<f64>)), String> {
    let words: Vec<&str> = text.split_whitespace().skip(1).collect();
    let number = |w: &str| {
        parse_spice_number(w)
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!(".step: '{w}' is no number"))
    };
    match words.as_slice() {
        ["param", name, "list", vs @ ..] if !vs.is_empty() => {
            let v: Vec<f64> = vs.iter().map(|w| number(w)).collect::<Result<_, _>>()?;
            Ok(((*name).to_owned(), (Some(v.len() as u128), v)))
        }
        ["param", name, start, stop, incr] => {
            let (a, b, d) = (number(start)?, number(stop)?, number(incr)?);
            Ok(((*name).to_owned(), linear(a, b, d)?))
        }
        [kind @ ("dec" | "oct"), "param", name, start, stop, points] => {
            let (a, b) = (number(start)?, number(stop)?);
            let n = points
                .parse::<u32>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| {
                    format!(".step: '{points}' points must be a whole number above 0")
                })?;
            let base = if *kind == "dec" { 10.0 } else { 2.0 };
            Ok(((*name).to_owned(), logarithmic(a, b, base, n)?))
        }
        _ => Err(SYNTAX.to_owned()),
    }
}

/// `a, a + d, ...` up to `b`: their number, and the values up to [`MAX_STEP_RUNS`].
fn linear(a: f64, b: f64, d: f64) -> Result<(Count, Vec<f64>), String> {
    if d == 0.0 || (b - a) * d < 0.0 {
        return Err(".step: the increment does not lead from start to stop".to_owned());
    }
    let n = ((b - a) / d + 1e-9).floor();
    // Too many is E1050 with the others (LoHuWiKa#206), not a syntax error.
    if !n.is_finite() || n >= 1e30 {
        return Ok((None, Vec::new()));
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = n as u128 + 1;
    if count > MAX_STEP_RUNS {
        return Ok((Some(count), Vec::new()));
    }
    Ok((Some(count), (0..count).map(|k| a + d * k as f64).collect()))
}

/// `points` values per factor `base` (10 or 2) from `a` up to `b`: their number, and the
/// values up to [`MAX_STEP_RUNS`].
fn logarithmic(a: f64, b: f64, base: f64, points: u32) -> Result<(Count, Vec<f64>), String> {
    if a <= 0.0 || b < a {
        return Err(".step: dec and oct need 0 < start <= stop".to_owned());
    }
    // LoHuWiKa#368: far too many are refused before anything is built. Near the limit the loop counts.
    let ratio = match b / a {
        r if r.is_finite() => lohuwika_math::ln(r),
        _ => lohuwika_math::ln(b) - lohuwika_math::ln(a),
    };
    let factors = ratio / lohuwika_math::ln(base);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = (f64::from(points) * factors + 1e-9).floor() as u128 + 1;
    if count > MAX_STEP_RUNS + 2 {
        return Ok((Some(count), Vec::new()));
    }
    // Multiply instead of powers: the bits do not depend on the system (LoHuWiKa#009).
    let mut out = Vec::new();
    let factor = nth_root(base, points);
    let mut k = 0u32;
    let mut v = a;
    while v <= b * (1.0 + 1e-9) {
        out.push(v);
        if out.len() as u128 > MAX_STEP_RUNS {
            return Ok((Some(count.max(MAX_STEP_RUNS + 1)), Vec::new()));
        }
        k += 1;
        // Every full decade or octave exactly, in between by the factor.
        v = if k % points == 0 {
            a * repeat(base, k / points)
        } else {
            out[out.len() - 1] * factor
        };
    }
    Ok((Some(out.len() as u128), out))
}

/// `base` to the power `n`, by multiplication.
fn repeat(base: f64, n: u32) -> f64 {
    (0..n).fold(1.0, |p, _| p * base)
}

/// Most factors that [`nth_root`] multiplies one by one.
const MOST_FACTORS: u32 = 3_000_000;

/// Whether `x^n < base`, for `x` of 1 or more.
fn power_is_below(x: f64, n: u32, base: f64) -> bool {
    if n > MOST_FACTORS {
        // Square and multiply (LoHuWiKa#368): 32 steps, but other last bits than one by one.
        let (mut p, mut square, mut left) = (1.0, x, n);
        while left > 0 {
            if left % 2 == 1 {
                p *= square;
            }
            square *= square;
            left /= 2;
        }
        return p < base;
    }
    // The product never falls, so it can stop at `base`.
    let mut p = 1.0;
    (0..n).all(|_| {
        p *= x;
        p < base
    })
}

/// `x` with `x^n = base` (bisection, the same bits on every system).
fn nth_root(base: f64, n: u32) -> f64 {
    if n == 1 {
        return base;
    }
    let (mut lo, mut hi) = (1.0_f64, base);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if mid == lo || mid == hi {
            // Nothing between them: every further turn would give the same.
            break;
        }
        if power_is_below(mid, n, base) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netlist::{read_spice_text, ReadOptions};

    fn sweep(lines: &str) -> Result<Option<StepSweep>, StepError> {
        let deck = read_spice_text(
            &format!("t\n.param r=1k c=1u\n{lines}"),
            ".",
            "x.cir",
            &ReadOptions::default(),
        );
        step_sweep(&deck)
    }

    #[test]
    fn linear_list_and_logarithmic_steps() {
        let s = sweep(".step param r 1k 3k 1k\n")
            .expect("valid")
            .expect("steps");
        assert_eq!(s.runs, vec![vec![1000.0], vec![2000.0], vec![3000.0]]);
        let s = sweep(".step param r list 1k 4.7k\n")
            .expect("valid")
            .expect("steps");
        assert_eq!(s.runs, vec![vec![1000.0], vec![4700.0]]);
        let s = sweep(".step dec param r 1 100 2\n")
            .expect("valid")
            .expect("steps");
        let v: Vec<f64> = s.runs.iter().map(|r| r[0]).collect();
        assert_eq!(v.len(), 5);
        assert_eq!((v[0], v[2], v[4]), (1.0, 10.0, 100.0));
        assert!((v[1] - 10f64.sqrt()).abs() < 1e-12, "{v:?}");
        let s = sweep(".step oct param r 1 8 1\n")
            .expect("valid")
            .expect("steps");
        assert_eq!(s.runs.len(), 4);
        // Decreasing steps reach the stop value as well.
        let s = sweep(".step param r 3 1 -1\n")
            .expect("valid")
            .expect("steps");
        assert_eq!(s.runs, vec![vec![3.0], vec![2.0], vec![1.0]]);
    }

    #[test]
    fn nested_steps_give_all_combinations_first_line_outside() {
        let s = sweep(".step param r list 1 2\n.step param c list 5 6 7\n")
            .expect("valid")
            .expect("valid");
        assert_eq!(s.params, vec!["r", "c"]);
        assert_eq!(s.runs.len(), 6);
        assert_eq!(s.runs[0], vec![1.0, 5.0]);
        assert_eq!(s.runs[1], vec![1.0, 6.0]);
        assert_eq!(s.runs[5], vec![2.0, 7.0]);
    }

    #[test]
    fn no_step_and_bad_steps() {
        assert_eq!(sweep(""), Ok(None));
        let e = sweep(".step param r 1 20000 1\n").expect_err("refused");
        assert_eq!(
            (e.code, e.message.as_str()),
            ("E1050", ".step gives 20000 runs, limit 10000")
        );
        assert_eq!(
            sweep(".step param r list 1 2\n.step param c 1 5000 1\n")
                .expect("valid")
                .expect("valid")
                .runs
                .len(),
            10000
        );
        let e = sweep(".step param r list 1 2\n.step param c 1 5001 1\n").expect_err("refused");
        assert_eq!(e.message, ".step gives 10002 runs, limit 10000");
        for bad in [
            ".step param r\n",
            ".step param r 1 2 0\n",
            ".step param r 1 2 -1\n",
            ".step dec param r 0 10 3\n",
            ".step dec param r 1 10 0\n",
            ".step param r list 1 x\n",
            ".step r 1 2 1\n",
        ] {
            assert_eq!(sweep(bad).expect_err("refused").code, "E1053", "{bad}");
        }
        let four = ".step param r list 1\n.step param c list 1\n.step param a list 1\n\
                    .step param b list 1\n";
        assert_eq!(sweep(four).expect_err("refused").code, "E1053");
        let twice = ".step param r list 1\n.step param r list 2\n";
        assert!(sweep(twice)
            .expect_err("refused")
            .message
            .contains("stepped twice"));
    }

    /// LoHuWiKa#206 C1, C2, C4: the count does not wrap; too many values is E1050.
    #[test]
    fn huge_counts_are_e1050() {
        // 2^53 values per line: 2^159 runs wrapped to 0 before.
        let big = ".step param r 0 9007199254740991 1\n";
        let three = format!(
            "{big}{}{}",
            big.replace(" r ", " c "),
            big.replace(" r ", " a ")
        );
        let e = sweep(&three).expect_err("refused");
        assert_eq!(
            (e.code, e.message.as_str()),
            ("E1050", ".step gives more than 10^30 runs, limit 10000")
        );
        let e = sweep(".step param r 1 1e31 1\n").expect_err("refused");
        assert_eq!(
            (e.code, e.message.as_str()),
            ("E1050", ".step gives more than 10^30 runs, limit 10000")
        );
        let e = sweep(&format!("{big}{}", big.replace(" r ", " c "))).expect_err("refused");
        assert_eq!(
            e.message,
            ".step gives 81129638414606681695789005144064 runs, limit 10000"
        );
        assert_eq!(
            sweep(".step param r 1 10000 1\n")
                .expect("valid")
                .expect("steps")
                .runs
                .len(),
            10000
        );
    }

    /// LoHuWiKa#206 C3: dec and oct name their real count.
    #[test]
    fn logarithmic_counts_are_real() {
        for (line, count) in [
            (".step dec param r 1 1e6 3000\n", 18001),
            (".step dec param r 1 1e6 1667\n", 10003),
            (".step oct param r 1 1024 2000\n", 20001),
        ] {
            let e = sweep(line).expect_err("refused");
            assert_eq!(
                e.message,
                format!(".step gives {count} runs, limit 10000"),
                "{line}"
            );
        }
        // Just below the limit the values are built: same count.
        let s = sweep(".step dec param r 1 1e6 1666\n")
            .expect("valid")
            .expect("steps");
        assert_eq!(s.runs.len(), 9997);
    }

    /// LoHuWiKa#368: `run` on a thread of its own; fails when it takes longer than 5 s.
    fn in_time(line: &'static str) -> Result<Option<StepSweep>, StepError> {
        let (send, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || send.send(sweep(line)));
        done.recv_timeout(std::time::Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("no answer: {line}"))
    }

    /// LoHuWiKa#368 C1: far too many points are refused at once.
    #[test]
    fn t368_very_many_points_are_refused_at_once() {
        for (line, count) in [
            (".step dec param r 1 10 1000000000\n", 1_000_000_001_u64),
            (".step dec param r 1 10 4294967295\n", 4_294_967_296),
            (".step oct param r 1 4 1000000000\n", 2_000_000_001),
        ] {
            let e = in_time(line).expect_err("refused");
            let want = format!(".step gives {count} runs, limit 10000");
            assert_eq!((e.code, e.message), ("E1050", want));
        }
    }

    /// LoHuWiKa#368 C3: a tiny range with very many points has few values.
    #[test]
    fn t368_tiny_range_ends() {
        let s = in_time(".step dec param r 1 1.0000001 1000000000\n");
        let runs = s.expect("valid").expect("steps").runs;
        // 1e9 * log10(1.0000001) = 43.4, and 1e-9 more at the end.
        assert_eq!(runs.len(), 44);
        for (k, v) in runs.iter().enumerate() {
            // The steps are 2.3e-9 wide; the product of up to 43 factors is rounded each time.
            let want = lohuwika_math::exp(k as f64 * std::f64::consts::LN_10 / 1e9);
            assert!((v[0] - want).abs() < 3e-14, "{k}: {v:?}");
        }
    }

    /// LoHuWiKa#368 C2: sweeps inside the limit keep their bits. Values from before the change.
    #[test]
    fn t368_values_keep_their_bits() {
        for (base, points, bits) in [
            (10.0, 1, 0x4024_0000_0000_0000),
            (10.0, 10, 0x3ff4_248e_f8fc_2604),
            (10.0, 3333, 0x3ff0_02d4_a742_c9e6),
            (2.0, 3, 0x3ff4_28a2_f98d_728b),
            (10.0, 1_000_000, 0x3ff0_0002_6a18_9ffa),
        ] {
            assert_eq!(nth_root(base, points).to_bits(), bits, "{base} {points}");
        }
    }

    #[test]
    fn an_increment_must_lead_from_start_to_stop() {
        for bad in ["1 2 0", "1 1 0", "1 2 -1", "2 1 1"] {
            let e = sweep(&format!(".step param r {bad}\n")).expect_err(bad);
            let want = ".step: the increment does not lead from start to stop";
            assert_eq!((e.code, e.message.as_str()), ("E1053", want), "{bad}");
        }
        // Start and stop in one point: one run, for either sign.
        for good in ["1 1 1", "1 1 -1"] {
            let s = sweep(&format!(".step param r {good}\n")).expect(good);
            assert_eq!(s.expect("steps").runs, [[1.0]], "{good}");
        }
    }

    #[test]
    fn dec_and_oct_need_a_positive_rising_range() {
        for bad in ["dec param r 0 10", "dec param r -1 10", "oct param r 2 1"] {
            let e = sweep(&format!(".step {bad} 3\n")).expect_err(bad);
            let want = ".step: dec and oct need 0 < start <= stop";
            assert_eq!((e.code, e.message.as_str()), ("E1053", want), "{bad}");
        }
        for kind in ["dec", "oct"] {
            let s = sweep(&format!(".step {kind} param r 2 2 3\n")).expect(kind);
            assert_eq!(s.expect("steps").runs, [[2.0]], "{kind}");
        }
    }
}
