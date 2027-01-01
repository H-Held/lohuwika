// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --period-cache` (LoHuWiKa#031): options, messages and the comment line before the
//! CSV. Docs: `docs/api/period-cache.md`.

use std::io::Write;

use lohuwika_core::pattern::{PatternReport, PatternStatus};
use lohuwika_core::period_cache::{PeriodCacheReport, PeriodCacheSettings};
use lohuwika_spice::expr::parse_spice_number;

use crate::{csv, report, usage_error};

/// The options as given.
#[derive(Clone, Debug, Default)]
pub(crate) struct PeriodCache {
    on: bool,
    q: Option<u8>,
    guard: Option<f64>,
}

impl PeriodCache {
    /// Take the option `name`, `value` is the next argument. Returns whether `value` was used, or
    /// the exit code of an error; `None`: not an option of this module.
    pub(crate) fn option(
        &mut self,
        name: &str,
        value: Option<&String>,
        err: &mut dyn Write,
    ) -> Option<Result<bool, i32>> {
        match name {
            "--period-cache" => {
                self.on = true;
                return Some(Ok(false));
            }
            "--cache-q" => match value.map(String::as_str) {
                Some("1") => self.q = Some(1),
                Some("3") => self.q = Some(3),
                Some("10") => self.q = Some(10),
                _ => {
                    let text = "--cache-q must be 1, 3 or 10";
                    return Some(Err(report::usage_code(err, "E0371", text)));
                }
            },
            "--cache-guard" => match value.and_then(|v| parse_spice_number(v)) {
                Some(g) if g > 0.0 && g <= 1.0 => self.guard = Some(g),
                _ => {
                    let text = "--cache-guard must be in (0, 1]";
                    return Some(Err(report::usage_code(err, "E0372", text)));
                }
            },
            _ => return None,
        }
        Some(Ok(true))
    }

    /// Settings of the cache, `None` without `--period-cache`; else the exit code of an error.
    /// `steady`: `--steady` is given, `other`: options that exclude the cache.
    pub(crate) fn settings(
        &self,
        steady: bool,
        other: &[(bool, &str)],
        err: &mut dyn Write,
    ) -> Result<Option<PeriodCacheSettings>, i32> {
        if !self.on {
            let given = [
                (self.q.is_some(), "--cache-q"),
                (self.guard.is_some(), "--cache-guard"),
            ];
            return match given.iter().find(|(g, _)| *g) {
                Some((_, o)) => Err(usage_error(err, &format!("{o} needs --period-cache"))),
                None => Ok(None),
            };
        }
        if !steady {
            let text = "--period-cache needs --steady <probe>";
            return Err(report::usage_code(err, "E0370", text));
        }
        if let Some((_, o)) = other.iter().find(|(g, _)| *g) {
            let text = format!("--period-cache cannot be used with {o}");
            return Err(usage_error(err, &text));
        }
        let usual = PeriodCacheSettings::default();
        Ok(Some(PeriodCacheSettings {
            q: self.q.unwrap_or(usual.q),
            guard: self.guard.unwrap_or(usual.guard),
            ..usual
        }))
    }
}

fn g(v: f64) -> String {
    let mut text = String::new();
    csv::push_g(&mut text, v, 6);
    text
}

/// Reasons that hold for the whole run, whether a pattern was found or not. The same texts as in `sim/circuit/table.rs`
/// of `lohuwika-core`.
fn never(why: &str) -> bool {
    [
        "the general solver runs this circuit",
        "method=gear has no cache",
    ]
    .contains(&why)
}

/// The messages after the run: W0370 per dropped entry, then the result, or W0371 or W0372 when no
/// period was repeated.
pub(crate) fn print(
    done: Option<&PeriodCacheReport>,
    pattern: Option<&PatternReport>,
    err: &mut dyn Write,
) {
    let Some(r) = done else {
        return;
    };
    for d in &r.deviations {
        let _ = writeln!(
            err,
            "warning W0370: period cache: guard deviation {} exceeds tolerance, entry dropped",
            g(*d)
        );
    }
    let c = r.counts;
    let settled = pattern.is_some_and(|p| p.status == PatternStatus::Settled);
    if c.skipped_periods == 0 {
        let _ = match r.off {
            // With a guard of 1 nothing is wrong.
            None => writeln!(err, "period cache: no period replayed"),
            Some(why) if settled || c.hits + c.misses > 0 || never(why) => writeln!(
                err,
                "warning W0372: period cache: {why}, running without cache"
            ),
            Some(_) => writeln!(
                err,
                "warning W0371: period cache: no recurring pattern, running without cache"
            ),
        };
        return;
    }
    if let Some(why) = r.off {
        let _ = writeln!(
            err,
            "warning W0372: period cache: {why}, going on without cache"
        );
    }
    let mut line = format!(
        "period cache: {} of {} settled periods replayed, {} checked, {} dropped",
        c.skipped_periods,
        c.hits + c.misses,
        c.recomputed,
        c.dropped
    );
    if let (Some(e), Some(t)) = (r.phase_error_s, r.period_s) {
        line.push_str(&format!(
            ", estimated phase error {} s ({} % of a period)",
            g(e),
            g(100.0 * e / t)
        ));
    }
    let _ = writeln!(err, "{line}");
}

/// First line of the CSV; `None`: no period was replayed.
pub(crate) fn comment(done: Option<&PeriodCacheReport>) -> Option<String> {
    let r = done?;
    let (first, last) = r.repeated?;
    let inside = (last + 1 - first).saturating_sub(r.counts.skipped_periods);
    Some(format!(
        "# cache: periods {first}..{last} replayed, except {inside} simulated in between"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_core::period_cache::PeriodCacheCounts;

    fn printed(r: &PeriodCacheReport) -> String {
        let mut err = Vec::new();
        print(Some(r), None, &mut err);
        String::from_utf8(err).expect("UTF-8")
    }

    fn dropped() -> PeriodCacheReport {
        PeriodCacheReport {
            counts: PeriodCacheCounts {
                hits: 95,
                misses: 5,
                recomputed: 5,
                dropped: 1,
                skipped_periods: 90,
            },
            repeated: Some((11, 105)),
            period_s: Some(1e-3),
            phase_error_s: Some(1e-6),
            deviations: vec![2.5],
            off: None,
        }
    }

    #[test]
    fn cache031_c07_w0370_per_dropped_entry() {
        assert_eq!(
            printed(&dropped()),
            "warning W0370: period cache: guard deviation 2.5 exceeds tolerance, entry dropped\n\
             period cache: 90 of 100 settled periods replayed, 5 checked, 1 dropped, estimated \
             phase error 1e-06 s (0.1 % of a period)\n"
        );
        assert_eq!(
            comment(Some(&dropped())).as_deref(),
            Some("# cache: periods 11..105 replayed, except 5 simulated in between")
        );
    }

    /// Negative: nothing dropped, nothing replayed, no cache.
    #[test]
    fn cache031_c08_no_w0370_without_a_drop() {
        let mut r = dropped();
        r.deviations.clear();
        assert!(!printed(&r).contains("W0370"));
        r.off = Some("too many entries were dropped");
        assert!(printed(&r).starts_with(
            "warning W0372: period cache: too many entries were dropped, going on without cache\n"
        ));
        assert_eq!(comment(Some(&PeriodCacheReport::default())), None);
        assert_eq!(comment(None), None);
    }
}
