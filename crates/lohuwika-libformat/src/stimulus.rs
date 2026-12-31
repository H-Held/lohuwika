// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Stimulus modes of driving quantities (SPEC section 6.3, LoHuWiKa#012): the text after
//! `.stim <instance> <drive>` in a netlist, and the values of `stim` in `[[tests]]`.
//!
//! ```
//! use lohuwika_libformat::stimulus::{parse, Mode};
//! assert_eq!(parse("steps 0:1 2m:3"), Ok(Mode::Steps(vec![(0.0, 1.0), (2e-3, 3.0)])));
//! assert_eq!(parse("wobble 1").unwrap_err().code, "E0268");
//! ```

use crate::util::is_lower_ident;

/// Names of the modes.
pub const MODES: [&str; 7] = [
    "constant", "steps", "ramp", "pwl", "sine", "profile", "random",
];

/// A stimulus as written, values in the unit of the drive, times in s.
#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    /// One value.
    Constant(f64),
    /// `(time, value)`: each value from its time on.
    Steps(Vec<(f64, f64)>),
    /// Straight line, constant before and after.
    Ramp {
        /// Value up to `start`.
        from: f64,
        /// Value from `end` on.
        to: f64,
        /// Start time.
        start: f64,
        /// End time.
        end: f64,
    },
    /// Column of a measurement file.
    Pwl {
        /// Path as written.
        file: String,
        /// Column, may be left out when there is only one.
        column: Option<String>,
    },
    /// `offset + amplitude * sin(2 pi freq t + phase)`.
    Sine {
        /// Mean value.
        offset: f64,
        /// Amplitude.
        amplitude: f64,
        /// Frequency in Hz.
        frequency: f64,
        /// Phase in degrees.
        phase: f64,
    },
    /// Profile of a library.
    Profile(String),
    /// Gaussian noise behind a first-order low-pass.
    Random {
        /// Mean value.
        mean: f64,
        /// Standard deviation.
        sigma: f64,
        /// Corner frequency of the low-pass in Hz.
        bandwidth: f64,
        /// Seed.
        seed: u64,
    },
}

impl Mode {
    /// Name of the mode in a netlist.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Constant(_) => "constant",
            Self::Steps(_) => "steps",
            Self::Ramp { .. } => "ramp",
            Self::Pwl { .. } => "pwl",
            Self::Sine { .. } => "sine",
            Self::Profile(_) => "profile",
            Self::Random { .. } => "random",
        }
    }
}

/// Text that is no stimulus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StimulusError {
    /// `E0266`, `E0268`, `E0269` or `E0270`.
    pub code: &'static str,
    /// One-line message.
    pub message: String,
}

fn fail<T>(code: &'static str, message: impl Into<String>) -> Result<T, StimulusError> {
    Err(StimulusError {
        code,
        message: message.into(),
    })
}

/// Number with an optional SPICE suffix (`2m`, `1meg`, `10us`); `None`: not a finite number.
#[must_use]
pub fn number(text: &str) -> Option<f64> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let mut end = usize::from(text.starts_with(['+', '-']));
    let whole = digits(&text[end..]);
    end += whole;
    let mut fraction = 0;
    if text[end..].starts_with('.') {
        fraction = digits(&text[end + 1..]);
        end += 1 + fraction;
    }
    if whole + fraction == 0 {
        return None;
    }
    let mantissa = &text[..end];
    let mut exponent = 0_i32;
    if let Some(rest) = text[end..].strip_prefix(['e', 'E']) {
        let sign = usize::from(rest.starts_with(['+', '-']));
        let n = digits(&rest[sign..]);
        if n > 0 {
            exponent = rest[..sign + n].parse().ok()?;
            end += 1 + sign + n;
        }
    }
    let suffix = text[end..].to_ascii_lowercase();
    if !suffix.bytes().all(|c| c.is_ascii_alphabetic()) || suffix.starts_with("mil") {
        return None;
    }
    let scale = match suffix.as_bytes() {
        [b'm', b'e', b'g', ..] => 6,
        [b't', ..] => 12,
        [b'g', ..] => 9,
        [b'k', ..] => 3,
        [b'm', ..] => -3,
        [b'u', ..] => -6,
        [b'n', ..] => -9,
        [b'p', ..] => -12,
        [b'f', ..] => -15,
        _ => 0,
    };
    let text = format!("{mantissa}e{}", exponent.saturating_add(scale));
    text.parse().ok().filter(|v: &f64| v.is_finite())
}

/// Words and `key=value` pairs of a stimulus.
#[derive(Default)]
struct Words {
    plain: Vec<String>,
    keyed: Vec<(String, String)>,
}

/// Split at white space and commas; quotes keep a file name with spaces together.
fn words(text: &str) -> Result<Words, StimulusError> {
    // `None`: an equals sign outside of quotes.
    let mut tokens: Vec<Option<String>> = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    for c in text.chars() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            } else {
                word.get_or_insert_with(String::new).push(c);
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            word.get_or_insert_with(String::new);
        } else if c.is_ascii_whitespace() || c == ',' || c == '=' {
            tokens.extend(word.take().map(Some));
            if c == '=' {
                tokens.push(None);
            }
        } else {
            word.get_or_insert_with(String::new).push(c);
        }
    }
    if quote.is_some() {
        return fail("E0270", "quote without end");
    }
    tokens.extend(word.map(Some));
    let mut out = Words::default();
    let mut rest = tokens.as_slice();
    loop {
        rest = match rest {
            [] => return Ok(out),
            [Some(key), None, Some(value), tail @ ..] => {
                out.keyed.push((key.to_ascii_lowercase(), value.clone()));
                tail
            }
            [Some(word), tail @ ..] if !matches!(tail, [None, ..]) => {
                out.plain.push(word.clone());
                tail
            }
            _ => return fail("E0270", "expected key=value"),
        };
    }
}

/// Arguments of one mode.
struct Args<'a> {
    mode: &'static str,
    usage: &'static str,
    plain: &'a [String],
    keyed: &'a [(String, String)],
}

impl Args<'_> {
    fn bad<T>(&self, why: &str) -> Result<T, StimulusError> {
        fail(
            "E0270",
            format!("{}: {why}; expected {}", self.mode, self.usage),
        )
    }

    fn number(&self, text: &str) -> Result<f64, StimulusError> {
        match number(text) {
            Some(v) => Ok(v),
            None => self.bad(&format!("'{text}' is not a finite number")),
        }
    }

    /// `least` to `most` numbers, and no keys but `keys`.
    fn numbers(&self, least: usize, most: usize, keys: &[&str]) -> Result<Vec<f64>, StimulusError> {
        self.only(keys)?;
        if !(least..=most).contains(&self.plain.len()) {
            return self.bad(&format!("{} values given", self.plain.len()));
        }
        self.plain.iter().map(|t| self.number(t)).collect()
    }

    fn only(&self, keys: &[&str]) -> Result<(), StimulusError> {
        for (k, (key, _)) in self.keyed.iter().enumerate() {
            if !keys.contains(&key.as_str()) {
                return self.bad(&format!("unknown key '{key}'"));
            }
            if self.keyed[..k].iter().any(|(other, _)| other == key) {
                return self.bad(&format!("key '{key}' given twice"));
            }
        }
        Ok(())
    }

    fn key(&self, name: &str) -> Option<&str> {
        let hit = self.keyed.iter().find(|(k, _)| k == name)?;
        Some(hit.1.as_str())
    }
}

/// Usage text of a mode.
fn usage(mode: &str) -> &'static str {
    match mode {
        "constant" => "constant <v>",
        "steps" => "steps <t0>:<v0> <t1>:<v1> ...",
        "ramp" => "ramp <v_from> <v_to> <t_start> <t_end>",
        "pwl" => "pwl file=<csv> [col=<name>]",
        "sine" => "sine <offset> <amplitude> <freq_Hz> [phase_deg]",
        "profile" => "profile <name>",
        _ => "random <mean> <sigma> <bandwidth_Hz> seed=<n>",
    }
}

/// Read a stimulus: the mode and its arguments.
///
/// # Errors
/// `E0268` unknown mode, `E0269` times in the wrong order, `E0266` no seed, `E0270` any other
/// problem of the arguments.
pub fn parse(text: &str) -> Result<Mode, StimulusError> {
    let words = words(text)?;
    let Some((first, plain)) = words.plain.split_first() else {
        let list = MODES.join(", ");
        return fail("E0270", format!("no stimulus mode; modes: {list}"));
    };
    let Some(mode) = MODES.into_iter().find(|m| m.eq_ignore_ascii_case(first)) else {
        return fail("E0268", format!("unknown stimulus mode '{first}'"));
    };
    let a = Args {
        mode,
        usage: usage(mode),
        plain,
        keyed: &words.keyed,
    };
    match mode {
        "constant" => Ok(Mode::Constant(a.numbers(1, 1, &[])?[0])),
        "steps" => steps(&a),
        "ramp" => {
            let v = a.numbers(4, 4, &[])?;
            if v[3] <= v[2] {
                return fail("E0269", "ramp: t_end <= t_start");
            }
            Ok(Mode::Ramp {
                from: v[0],
                to: v[1],
                start: v[2],
                end: v[3],
            })
        }
        "pwl" => {
            a.only(&["file", "col"])?;
            match (a.key("file"), plain.first()) {
                (_, Some(extra)) => a.bad(&format!("unexpected '{extra}'")),
                (None | Some(""), _) => a.bad("no file"),
                (Some(file), None) => Ok(Mode::Pwl {
                    file: file.to_owned(),
                    column: a.key("col").map(str::to_owned),
                }),
            }
        }
        "sine" => {
            let v = a.numbers(3, 4, &[])?;
            if v[2] <= 0.0 {
                return a.bad("the frequency must be positive");
            }
            Ok(Mode::Sine {
                offset: v[0],
                amplitude: v[1],
                frequency: v[2],
                phase: v.get(3).copied().unwrap_or(0.0),
            })
        }
        "profile" => {
            a.only(&[])?;
            let [name] = plain else {
                return a.bad(&format!("{} names given", plain.len()));
            };
            let name = name.to_ascii_lowercase();
            if !is_lower_ident(&name) {
                return a.bad(&format!("'{name}' is not a profile name"));
            }
            Ok(Mode::Profile(name))
        }
        _ => {
            let v = a.numbers(3, 3, &["seed"])?;
            let Some(seed) = a.key("seed") else {
                return fail("E0266", "random stimulus needs seed");
            };
            let Ok(seed) = seed.parse::<u64>() else {
                return a.bad(&format!("seed '{seed}' is not a whole number from 0 on"));
            };
            if v[1] < 0.0 {
                return a.bad("sigma must not be negative");
            }
            if v[2] <= 0.0 {
                return a.bad("the bandwidth must be positive");
            }
            Ok(Mode::Random {
                mean: v[0],
                sigma: v[1],
                bandwidth: v[2],
                seed,
            })
        }
    }
}

fn steps(a: &Args<'_>) -> Result<Mode, StimulusError> {
    a.only(&[])?;
    if a.plain.is_empty() {
        return a.bad("no step given");
    }
    let mut points: Vec<(f64, f64)> = Vec::new();
    for word in a.plain {
        let Some((t, v)) = word.split_once(':') else {
            return a.bad(&format!("'{word}' is not <time>:<value>"));
        };
        let point = (a.number(t)?, a.number(v)?);
        if points.last().is_some_and(|last| point.0 <= last.0) {
            return fail("E0269", "steps: time not increasing");
        }
        points.push(point);
    }
    Ok(Mode::Steps(points))
}

#[cfg(test)]
mod tests;
