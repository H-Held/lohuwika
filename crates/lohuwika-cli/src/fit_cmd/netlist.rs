// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Subcircuit of a rational model (LoHuWiKa#079, `docs/api/fit-rational.md`).
//!
//! Every pole or pair is a part of its own of first or second order: the coefficients of one
//! polynomial for all poles would lose digits with a high order. The parts are in series between the
//! output pins. The state of a part has the size of its share of the output voltage, so the
//! tolerances of the run apply to it.

use std::fmt::Write as _;

use lohuwika_math::vector_fit::{Model, Pole, Term};

/// What the curve is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// Volt per ampere of a part with two pins.
    Impedance,
    /// Volt per volt.
    Transfer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    Laplace,
    Rlc,
}

/// `(a s + b) / (s^2 + 2 alpha s + w^2)`
struct Second {
    a: f64,
    b: f64,
    alpha: f64,
    /// Imaginary part of the pole.
    im: f64,
    w: f64,
}

impl Second {
    fn new(re: f64, im: f64, t: &Term) -> Self {
        Self {
            a: 2.0 * t.residue.re,
            b: -2.0 * (t.residue.re * re + t.residue.im * im),
            alpha: -re,
            im,
            w: t.pole.size(),
        }
    }

    /// `L` with a series and `C` with a parallel resistor, when all of them are positive.
    fn tank(&self, k: usize) -> Option<String> {
        let z = self.b / self.a;
        if self.a <= 0.0 || !(0.0..=2.0 * self.alpha).contains(&z) {
            return None;
        }
        let c = 1.0 / self.a;
        let q = (z - self.alpha) * (z - self.alpha) + self.im * self.im;
        let l = self.a / q;
        let parallel = c * (2.0 * self.alpha - z);
        let mut text = format!("C{k} {{a}} {{b}} {c:e}\n");
        if z <= 1e-12 * self.w {
            let _ = writeln!(text, "L{k} {{a}} {{b}} {l:e}");
        } else {
            let _ = writeln!(text, "L{k} {{a}} t{k} {l:e}\nR{k}s t{k} {{b}} {:e}", z * l);
        }
        if parallel > 1e-12 * self.w * c {
            let _ = writeln!(text, "R{k}p {{a}} {{b}} {:e}", 1.0 / parallel);
        }
        Some(text)
    }
}

/// The subcircuit `name`, and the number of parts that need controlled sources.
pub(super) struct Netlist {
    pub text: String,
    pub controlled: usize,
}

/// Lines of the subcircuit; `smallest` is the smallest size of the curve.
pub(super) fn subcircuit(
    model: &Model,
    name: &str,
    kind: Kind,
    form: Form,
    smallest: f64,
) -> Netlist {
    // Parts in series, `{a}` and `{b}` stand for their two nets.
    let mut parts: Vec<String> = Vec::new();
    let mut controlled = 0;
    let (pins, end, input) = match kind {
        Kind::Impedance => ("p n", ("p", "n"), "p x1"),
        Kind::Transfer => ("outp outn inp inn", ("outp", "outn"), "inp inn"),
    };
    // 1 A of an impedance is this voltage at the input of the parts.
    let mut direct = model.direct;
    // A falling step of the resistance, -|r| / (s + q), is R parallel to L minus R. While the
    // constant is large enough to give the R, no value is negative (skin effect, ferrites).
    let mut rising = vec![None; model.terms.len()];
    if form == Form::Rlc {
        for (t, rise) in model.terms.iter().zip(&mut rising) {
            if let Pole::Real(p) = t.pole {
                let r = t.residue.re / p;
                if r > 0.0 && r <= direct {
                    *rise = Some((r, r / -p));
                    direct -= r;
                }
            }
        }
        if direct.abs() <= 1e-12 * model.direct.abs() {
            direct = 0.0;
        }
    }
    let (sense, plain) = if kind == Kind::Transfer {
        (1.0, false)
    } else if direct >= 0.01 * smallest {
        (direct, true)
    } else {
        (smallest, false)
    };
    let gain = |g: f64| g / sense;
    for (k, t) in model.terms.iter().enumerate() {
        let k = k + 1;
        let inline = match (form, t.pole) {
            (Form::Laplace, _) => None,
            _ if rising[k - 1].is_some() => rising[k - 1]
                .map(|(r, l)| format!("R{k} {{a}} {{b}} {r:e}\nL{k} {{a}} {{b}} {l:e}\n")),
            (Form::Rlc, Pole::Real(p)) => {
                let r = t.residue.re;
                (r > 0.0).then(|| {
                    format!(
                        "C{k} {{a}} {{b}} {:e}\nR{k} {{a}} {{b}} {:e}\n",
                        1.0 / r,
                        r / -p
                    )
                })
            }
            (Form::Rlc, Pole::Pair { re, im }) => Second::new(re, im, t).tank(k),
        };
        if let Some(text) = inline {
            parts.push(text);
            continue;
        }
        controlled += 1;
        parts.extend(match form {
            Form::Laplace => vec![laplace(k, t, input, &gain)],
            Form::Rlc => beside(k, t, input, &gain),
        });
    }
    // The current is only needed by controlled sources.
    let sensed = kind == Kind::Impedance && (controlled > 0 || direct < 0.0);
    let mut first = Vec::new();
    if sensed {
        first.push(format!("Rs {{a}} {{b}} {sense:e}\n"));
        if !plain {
            // Takes the voltage of the resistor back and adds the constant.
            let rest = (direct - sense) / sense;
            first.push(format!("Ed {{a}} {{b}} {input} {rest:e}\n"));
        }
    } else if direct != 0.0 {
        first.push(match kind {
            Kind::Impedance => format!("Rd {{a}} {{b}} {direct:e}\n"),
            Kind::Transfer => format!("Ed {{a}} {{b}} {input} {direct:e}\n"),
        });
    }
    if model.slope > 0.0 {
        first.push(format!("Ls {{a}} {{b}} {:e}\n", model.slope));
    }
    first.append(&mut parts);
    if first.is_empty() {
        first.push("V0 {a} {b} 0\n".to_owned());
    }
    let mut text = format!(".subckt {name} {pins}\n");
    let count = first.len();
    for (k, part) in first.iter().enumerate() {
        let net = |at: usize| match at {
            0 => end.0.to_owned(),
            _ if at == count => end.1.to_owned(),
            _ => format!("x{at}"),
        };
        text += &part.replace("{a}", &net(k)).replace("{b}", &net(k + 1));
    }
    let _ = writeln!(text, ".ends {name}");
    Netlist { text, controlled }
}

/// The part as `laplace=` source with a peak near 1, its size is in the gain before it.
fn laplace(k: usize, t: &Term, input: &str, gain: &dyn Fn(f64) -> f64) -> String {
    let (size, h) = match t.pole {
        Pole::Real(p) => {
            let r = t.residue.re / -p;
            let sign = if r < 0.0 { "-1" } else { "1" };
            (r.abs(), format!("{sign}/(1+{:e}*s)", -1.0 / p))
        }
        Pole::Pair { re, im } => {
            let h = Second::new(re, im, t);
            let (n0, n1) = (h.b / h.w / h.w, h.a / h.w);
            let size = n0.abs().max(n1.abs());
            let text = format!(
                "({:e}{:+e}*s)/(1+{:e}*s+{:e}*s^2)",
                n0 / size,
                n1 / size / h.w,
                2.0 * h.alpha / h.w / h.w,
                1.0 / h.w / h.w
            );
            (size, text)
        }
    };
    format!(
        "E{k}g u{k} 0 {input} {:e}\nE{k} {{a}} {{b}} u{k} 0 laplace={h}\n",
        gain(size)
    )
}

/// The part from positive R, L and C beside the path, with sources that bring its voltage back:
/// for a part that alone would need negative values.
fn beside(k: usize, t: &Term, input: &str, gain: &dyn Fn(f64) -> f64) -> Vec<String> {
    let back = |net: &str, v: f64| {
        let sign = if v < 0.0 { -1 } else { 1 };
        format!("E{k}{net} {{a}} {{b}} {net}{k} 0 {sign}\n")
    };
    match t.pole {
        Pole::Real(p) => {
            let r = t.residue.re;
            let size = r.abs();
            vec![format!(
                "G{k} 0 m{k} {input} {:e}\nC{k} m{k} 0 {:e}\nR{k} m{k} 0 {:e}\n{}",
                gain(1.0),
                1.0 / size,
                size / -p,
                back("m", r)
            )]
        }
        Pole::Pair { re, im } => {
            let h = Second::new(re, im, t);
            let mut parts = Vec::new();
            if h.a != 0.0 {
                // a s / (...): current into L, C and R in parallel.
                let a = h.a.abs();
                parts.push(format!(
                    "G{k} 0 m{k} {input} {:e}\nC{k}m m{k} 0 {:e}\nL{k}m m{k} 0 {:e}\n\
                     R{k}m m{k} 0 {:e}\n{}",
                    gain(1.0),
                    1.0 / a,
                    a / h.w / h.w,
                    a / (2.0 * h.alpha),
                    back("m", h.a)
                ));
            }
            if h.b != 0.0 {
                // b / (...): voltage of C in series with R and L.
                parts.push(format!(
                    "E{k}d d{k} 0 {input} {:e}\nL{k}d d{k} e{k} {:e}\nR{k}d e{k} f{k} {:e}\n\
                     C{k}d f{k} 0 {:e}\n{}",
                    gain(h.b.abs() / h.w / h.w),
                    1.0 / h.w,
                    2.0 * h.alpha / h.w,
                    1.0 / h.w,
                    back("f", h.b)
                ));
            }
            parts
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_math::linalg::Complex;

    fn term(pole: Pole, re: f64, im: f64) -> Term {
        Term {
            pole,
            residue: Complex::new(re, im),
        }
    }

    fn made(terms: Vec<Term>, direct: f64, form: Form, kind: Kind) -> (String, usize) {
        let model = Model {
            terms,
            direct,
            slope: 0.0,
        };
        let n = subcircuit(&model, "m", kind, form, 1.0);
        (n.text, n.controlled)
    }

    #[test]
    fn a_model_of_nothing_is_a_short() {
        let got = made(Vec::new(), 0.0, Form::Rlc, Kind::Impedance);
        assert_eq!(got, (".subckt m p n\nV0 p n 0\n.ends m\n".to_owned(), 0));
    }

    #[test]
    fn a_constant_is_a_resistor_or_a_source_with_gain() {
        let (z, _) = made(Vec::new(), 5.0, Form::Laplace, Kind::Impedance);
        assert_eq!(z, ".subckt m p n\nRd p n 5e0\n.ends m\n");
        let (h, _) = made(Vec::new(), 5.0, Form::Laplace, Kind::Transfer);
        assert_eq!(
            h,
            ".subckt m outp outn inp inn\nEd outp outn inp inn 5e0\n.ends m\n"
        );
    }

    #[test]
    fn a_positive_real_pole_is_c_parallel_to_r() {
        // 2000 / (s + 1000): C = 1 / 2000, R = 2000 / 1000.
        let t = term(Pole::Real(-1000.0), 2000.0, 0.0);
        let got = made(vec![t], 0.0, Form::Rlc, Kind::Impedance);
        let want = ".subckt m p n\nC1 p n 5e-4\nR1 p n 2e0\n.ends m\n";
        assert_eq!(got, (want.to_owned(), 0));
    }

    #[test]
    fn a_falling_step_is_r_parallel_to_l_while_the_constant_gives_r() {
        // 10 - 1000 / (s + 1000): R = 1, L = R / 1000, 9 Ohm stay.
        let t = term(Pole::Real(-1000.0), -1000.0, 0.0);
        let got = made(vec![t], 10.0, Form::Rlc, Kind::Impedance);
        let want = ".subckt m p n\nRd p x1 9e0\nR1 x1 n 1e0\nL1 x1 n 1e-3\n.ends m\n";
        assert_eq!(got, (want.to_owned(), 0));
        // R = the whole constant: nothing stays.
        let (text, _) = made(vec![t], 1.0, Form::Rlc, Kind::Impedance);
        assert_eq!(text, ".subckt m p n\nR1 p n 1e0\nL1 p n 1e-3\n.ends m\n");
        // Less than R: it needs a controlled source.
        assert_eq!(made(vec![t], 0.5, Form::Rlc, Kind::Impedance).1, 1);
    }

    #[test]
    fn a_negative_laplace_part_keeps_its_sign_and_senses_the_current() {
        // -2000 / (s + 1000) = -2 / (1 + 0.001 s).
        let t = term(Pole::Real(-1000.0), -2000.0, 0.0);
        let got = made(vec![t], 0.0, Form::Laplace, Kind::Impedance);
        let want = ".subckt m p n\nRs p x1 1e0\nEd x1 x2 p x1 -1e0\nE1g u1 0 p x1 2e0\n\
                    E1 x2 n u1 0 laplace=-1/(1+1e-3*s)\n.ends m\n";
        assert_eq!(got, (want.to_owned(), 1));
    }

    #[test]
    fn a_pair_with_positive_elements_is_a_tank() {
        // (s + 1) / (s^2 + 2 s + 101): C = 1, parallel 1 Ohm, L = 1/100 with 0.01 Ohm.
        let t = term(Pole::Pair { re: -1.0, im: 10.0 }, 0.5, 0.0);
        let got = made(vec![t], 0.0, Form::Rlc, Kind::Impedance);
        let want = ".subckt m p n\nC1 p n 1e0\nL1 p t1 1e-2\nR1s t1 n 1e-2\nR1p p n 1e0\n\
                    .ends m\n";
        assert_eq!(got, (want.to_owned(), 0));
    }

    #[test]
    fn a_pair_that_needs_negative_elements_is_no_tank() {
        let tank = |re, im| {
            let pole = Pole::Pair { re: -1.0, im: 10.0 };
            Second::new(-1.0, 10.0, &term(pole, re, im)).tank(1)
        };
        // a < 0.
        assert_eq!(tank(-0.5, 0.0), None);
        // b < 0: b = -2 (-0.5 + 0.1 * 10) = -1.
        assert_eq!(tank(0.5, 0.1), None);
        // b / a = 3 > 2 alpha: b = -2 (-0.5 - 1) = 3.
        assert_eq!(tank(0.5, -0.1), None);
        let slope = Model {
            slope: 2.0,
            ..Model::default()
        };
        let n = subcircuit(&slope, "m", Kind::Impedance, Form::Rlc, 1.0);
        assert_eq!(n.text, ".subckt m p n\nLs p n 2e0\n.ends m\n");
    }
}
