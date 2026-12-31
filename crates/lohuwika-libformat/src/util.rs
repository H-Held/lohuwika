// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Small helpers shared by the whole library validator: typo suggestions,
//! text helpers, semantic versions and the naming rules of the spec.

use std::cmp::Ordering;

/// C `isspace` in the C locale.
pub fn is_c_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

/// Levenshtein distance over bytes.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// ASCII lower-casing, like `std::tolower` in the C locale.
pub fn to_lower(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// Returns the closest candidate if it is close enough to be a likely typo,
/// otherwise an empty string. Comparison ignores ASCII case.
pub fn suggest<S: AsRef<str>>(word: &str, candidates: &[S]) -> String {
    let lw = to_lower(word);
    let mut best: Option<&str> = None;
    let mut best_d = usize::MAX;
    for c in candidates {
        let c = c.as_ref();
        let lc = to_lower(c);
        let mut d = edit_distance(&lw, &lc);
        // Prefix matches ("resist" -> "resistance") count as close.
        if lw.len() >= 3 && lc.starts_with(&lw) {
            d = d.min(1);
        }
        if d < best_d {
            best_d = d;
            best = Some(c);
        }
    }
    let Some(best) = best else {
        return String::new();
    };
    if best.is_empty() {
        return String::new();
    }
    let limit = word.len().div_ceil(3).max(1);
    if best_d == 0 && best != word {
        return best.to_string();
    }
    if best_d > 0 && best_d <= limit {
        return best.to_string();
    }
    String::new()
}

/// "did you mean `x`?" or a list of allowed names (at most `max_list`).
pub fn suggestion_hint<S: AsRef<str>>(
    word: &str,
    candidates: &[S],
    what: &str,
    max_list: usize,
) -> String {
    let s = suggest(word, candidates);
    if !s.is_empty() {
        return format!("did you mean `{s}`?");
    }
    if candidates.is_empty() {
        return format!("no {what} is defined here");
    }
    format!("allowed {what}: {}", join_quoted(candidates, max_list))
}

/// Joins with ", " and wraps every item in backticks. `max_items == 0`
/// means no limit; otherwise a trailing ", ..." marks the omission.
pub fn join_quoted<S: AsRef<str>>(items: &[S], max_items: usize) -> String {
    let mut out = String::new();
    for (n, it) in items.iter().enumerate() {
        if max_items != 0 && n == max_items {
            out.push_str(", ...");
            break;
        }
        if n > 0 {
            out.push_str(", ");
        }
        out.push('`');
        out.push_str(it.as_ref());
        out.push('`');
    }
    out
}

/// Strips C-locale whitespace from both ends.
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_c_space)
}

/// Splits on a separator character; always returns at least one piece.
pub fn split(s: &str, sep: char) -> Vec<&str> {
    s.split(sep).collect()
}

/// JSON string escaping as done by the reference tool.
pub fn json_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

/// Converts a path to the display form used in diagnostics (forward slashes,
/// no leading "./").
pub fn display_path(path: &str) -> String {
    let mut p = path.replace('\\', "/");
    while let Some(rest) = p.strip_prefix("./") {
        p = rest.to_string();
    }
    p
}

/// Reads a whole file as text. `None` if it cannot be read. Invalid UTF-8
/// is replaced by U+FFFD.
pub fn read_text(path: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    })
}

/// Place of the first byte that is not UTF-8: 1-based line and byte column, and the byte. A byte
/// order mark at the start and the kind of line ends do not count, as for the text of a data file.
pub(crate) fn not_utf8(bytes: &[u8]) -> Option<(usize, usize, u8)> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let good = std::str::from_utf8(bytes).err()?.valid_up_to();
    let before = normalize_newlines(&String::from_utf8_lossy(&bytes[..good]));
    let line = before.rsplit('\n').next().unwrap_or_default();
    Some((before.split('\n').count(), line.len() + 1, bytes[good]))
}

fn is_lower(c: u8) -> bool {
    c.is_ascii_lowercase()
}

fn is_digit(c: u8) -> bool {
    c.is_ascii_digit()
}

/// ^[a-z][a-z0-9_]*$
pub fn is_lower_ident(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && is_lower(b[0]) && b.iter().all(|&c| is_lower(c) || is_digit(c) || c == b'_')
}

/// ^generic_[a-z0-9_]+$
pub fn is_part_id(s: &str) -> bool {
    match s.strip_prefix("generic_") {
        Some(rest) if !rest.is_empty() => rest
            .bytes()
            .all(|c| is_lower(c) || is_digit(c) || c == b'_'),
        _ => false,
    }
}

/// ^[A-Za-z0-9_]+$
pub fn is_pin_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// ^[A-Za-z][A-Za-z0-9_]*$
pub fn is_element_name(s: &str) -> bool {
    match s.as_bytes().first() {
        Some(c) if c.is_ascii_alphabetic() => is_pin_name(s),
        _ => false,
    }
}

/// ^[a-z][a-z0-9_-]*$
pub fn is_library_name(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && is_lower(b[0])
        && b.iter()
            .all(|&c| is_lower(c) || is_digit(c) || c == b'_' || c == b'-')
}

/// ^[a-z0-9_]+(/[a-z0-9_]+)*$
pub fn is_category(s: &str) -> bool {
    !s.is_empty()
        && split(s, '/').iter().all(|seg| {
            !seg.is_empty() && seg.bytes().all(|c| is_lower(c) || is_digit(c) || c == b'_')
        })
}

/// YYYY-MM-DD with month 1..12 and day 1..31.
pub fn is_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    for &i in &[0usize, 1, 2, 3, 5, 6, 8, 9] {
        if !is_digit(b[i]) {
            return false;
        }
    }
    let m = u32::from(b[5] - b'0') * 10 + u32::from(b[6] - b'0');
    let d = u32::from(b[8] - b'0') * 10 + u32::from(b[9] - b'0');
    (1..=12).contains(&m) && (1..=31).contains(&d)
}

/// Semantic version MAJOR.MINOR.PATCH[-prerelease].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: i64,
    pub minor: i64,
    pub patch: i64,
    pub pre: String,
}

fn parse_num_component(s: &str) -> Option<i64> {
    if s.is_empty() || s.len() > 9 {
        return None;
    }
    if s.len() > 1 && s.starts_with('0') {
        return None;
    }
    let mut v: i64 = 0;
    for c in s.bytes() {
        if !is_digit(c) {
            return None;
        }
        v = v * 10 + i64::from(c - b'0');
    }
    Some(v)
}

/// Parses MAJOR.MINOR.PATCH with an optional `-prerelease` suffix.
pub fn parse_semver(s: &str) -> Option<SemVer> {
    let (core, pre) = match s.find('-') {
        Some(dash) => {
            let pre = &s[dash + 1..];
            if pre.is_empty()
                || !pre
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
            {
                return None;
            }
            (&s[..dash], pre.to_string())
        }
        None => (s, String::new()),
    };
    let parts = split(core, '.');
    if parts.len() != 3 {
        return None;
    }
    Some(SemVer {
        major: parse_num_component(parts[0])?,
        minor: parse_num_component(parts[1])?,
        patch: parse_num_component(parts[2])?,
        pre,
    })
}

/// Order of two prerelease identifiers (SemVer 2.0.0, section 11): numbers by value and below
/// text, text by its bytes.
fn compare_identifiers(a: &str, b: &str) -> Ordering {
    let number = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    match (number(a), number(b)) {
        (true, true) => {
            // Any number of digits: the longer one is larger.
            let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
            (a.len(), a).cmp(&(b.len(), b))
        }
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.cmp(b),
    }
}

/// Orders two versions as SemVer 2.0.0, section 11; a release is greater than its prereleases.
///
/// ```
/// use lohuwika_libformat::util::{compare_semver, parse_semver};
/// let version = |s| parse_semver(s).expect("version");
/// assert!(compare_semver(&version("1.0.0-rc.2"), &version("1.0.0-rc.10")).is_lt());
/// ```
pub fn compare_semver(a: &SemVer, b: &SemVer) -> Ordering {
    (a.major, a.minor, a.patch)
        .cmp(&(b.major, b.minor, b.patch))
        .then_with(|| {
            if a.pre == b.pre {
                Ordering::Equal
            } else if a.pre.is_empty() {
                Ordering::Greater
            } else if b.pre.is_empty() {
                Ordering::Less
            } else {
                let (mut a, mut b) = (a.pre.split('.'), b.pre.split('.'));
                loop {
                    let order = match (a.next(), b.next()) {
                        (None, None) => return Ordering::Equal,
                        // More identifiers are higher when all before are equal.
                        (None, Some(_)) => Ordering::Less,
                        (Some(_), None) => Ordering::Greater,
                        (Some(a), Some(b)) => compare_identifiers(a, b),
                    };
                    if order.is_ne() {
                        return order;
                    }
                }
            }
        })
}

/// One comparator of a version requirement such as ">=1.2.0".
#[derive(Debug, Clone)]
pub struct VersionComparator {
    pub op: &'static str,
    pub version: SemVer,
}

const OPS: [&str; 7] = [">=", "<=", ">", "<", "=", "^", "~"];

/// Parses ">=1.2.0, <2.0.0", "^0.1.0", "~1.2.0" or "=1.0.0".
pub fn parse_version_req(s: &str) -> Option<Vec<VersionComparator>> {
    let mut out = Vec::new();
    for raw in split(s, ',') {
        let item = trim(raw);
        if item.is_empty() {
            return None;
        }
        let (op, rest) = match OPS.iter().find(|cand| item.starts_with(**cand)) {
            Some(cand) => (*cand, trim(&item[cand.len()..])),
            None => ("=", item),
        };
        let version = parse_semver(rest)?;
        out.push(VersionComparator { op, version });
    }
    if out.is_empty() {
        return None;
    }
    Some(out)
}

/// True if `v` satisfies every comparator.
pub fn version_satisfies(v: &SemVer, req: &[VersionComparator]) -> bool {
    req.iter().all(|c| {
        let cmp = compare_semver(v, &c.version);
        match c.op {
            "=" => cmp == Ordering::Equal,
            ">" => cmp == Ordering::Greater,
            ">=" => cmp != Ordering::Less,
            "<" => cmp == Ordering::Less,
            "<=" => cmp != Ordering::Greater,
            "^" => {
                cmp != Ordering::Less
                    && v.major == c.version.major
                    && (c.version.major != 0 || v.minor == c.version.minor)
            }
            "~" => {
                cmp != Ordering::Less && v.major == c.version.major && v.minor == c.version.minor
            }
            _ => false,
        }
    })
}

/// Normalises line endings (CRLF and CR to LF).
pub fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// Formats a number like C's `%g` (six significant digits).
pub fn fmt_g(v: f64) -> String {
    if v.is_nan() {
        return if v.is_sign_negative() {
            "-nan".into()
        } else {
            "nan".into()
        };
    }
    if v.is_infinite() {
        return if v < 0.0 { "-inf".into() } else { "inf".into() };
    }
    if v == 0.0 {
        return if v.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    // Exponent after rounding to 6 significant digits.
    let sci = format!("{:.5e}", v);
    let (mant, exp) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let x: i32 = exp.parse().unwrap_or(0);
    if !(-4..6).contains(&x) {
        let m = strip_zeros(mant);
        let sign = if x < 0 { '-' } else { '+' };
        format!("{m}e{sign}{:02}", x.abs())
    } else {
        let prec = (5 - x).max(0) as usize;
        strip_zeros(&format!("{:.*}", prec, v)).to_string()
    }
}

fn strip_zeros(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

/// True when `text` is one of the words `choices` of an `enum` parameter; case does not count.
///
/// ```
/// use lohuwika_libformat::util::is_choice;
/// let words = ["slow".to_owned(), "fast".to_owned()];
/// assert!(is_choice(&words, "Fast"));
/// assert!(!is_choice(&words, "fats"));
/// ```
#[must_use]
pub fn is_choice(choices: &[String], text: &str) -> bool {
    choices.iter().any(|c| c.eq_ignore_ascii_case(text))
}
