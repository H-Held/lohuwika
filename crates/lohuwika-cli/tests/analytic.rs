// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#082: transient results against exact Laplace solutions of linear circuits.
//!
//! The reference is maths only: transfer function, closed inverse transform. The tolerance is an
//! error bound, not a chosen number; its derivation is in `docs/TESTING.md`, "Exact solutions".

mod support;

use lohuwika_math::{cos, exp, sin};
use support::{broken_links, cli, repo_doc, Scratch, Table};

/// Relative and absolute solver tolerance of every case (`.options`).
const RELTOL: f64 = 1e-6;
const ABSTOL: f64 = 1e-9;
/// Fewest time points of a comparison.
const POINTS: usize = 200;

type Curve = Box<dyn Fn(f64) -> f64>;
type State = [f64; 2];

struct Case {
    name: &'static str,
    /// Element lines, the value of `R1` as a plain number at the end of its line.
    elements: String,
    /// Output column.
    column: &'static str,
    /// End and largest step, s.
    stop: f64,
    h: f64,
    /// Exact solution.
    exact: Curve,
    /// Bounds of the second and third derivative in the energy norm, in the unit of the column.
    m2: f64,
    m3: f64,
}

/// `|A^2 z|` and `|A^3 z|`: derivatives of the free response `e^(A t) z`. In the energy norm the
/// response of a passive circuit never grows, so the values at 0 hold for all `t`.
fn free(a: [State; 2], z: State) -> (f64, f64) {
    let mul = |z: State| {
        [
            a[0][0] * z[0] + a[0][1] * z[1],
            a[1][0] * z[0] + a[1][1] * z[1],
        ]
    };
    let norm = |z: State| (z[0] * z[0] + z[1] * z[1]).sqrt();
    let z2 = mul(mul(z));
    (norm(z2), norm(mul(z2)))
}

/// Step response of `H(s) = w0^2 / (s^2 + 2 a s + w0^2)`, real poles:
/// `H(s) / s = 1/s + (p2/(s - p1) - p1/(s - p2)) / (p1 - p2)`.
fn two_real_poles(u: f64, a: f64, w0: f64) -> Curve {
    let d = (a * a - w0 * w0).sqrt();
    let (p1, p2) = (-a + d, -a - d);
    Box::new(move |t| u * (1.0 + (p2 * exp(p1 * t) - p1 * exp(p2 * t)) / (p1 - p2)))
}

fn rc(name: &'static str, source: &str, exact: Curve, (m2, m3): (f64, f64)) -> Case {
    Case {
        name,
        elements: format!("V1 in 0 {source}\nR1 in out 1000\nC1 out 0 1u\n"),
        column: "v(out)",
        stop: 5e-3,
        h: 5e-6,
        exact,
        m2,
        m3,
    }
}

/// Series R, L, C behind a step of 5 V, output at C. `1 / (L C s^2 + R C s + 1)`.
/// Energy state `(sqrt(C) v, sqrt(L) i)`.
fn series_rlc(name: &'static str, r: f64, stop: f64, exact: fn(f64, f64) -> Curve) -> Case {
    let (l, c, u) = (1e-3, 1e-9_f64, 5.0);
    let (w0, a) = (1.0 / (l * c).sqrt(), r / (2.0 * l));
    let (m2, m3) = free([[0.0, w0], [-w0, -2.0 * a]], [u, 0.0]);
    Case {
        name,
        elements: format!("V1 in 0 5\nR1 in a {r}\nL1 a out 1m\nC1 out 0 1n\n"),
        column: "v(out)",
        stop,
        h: 1e-8,
        exact: exact(a, w0),
        m2,
        m3,
    }
}

fn cases() -> Vec<Case> {
    let tau = 1e-3; // 1 kOhm, 1 uF
    let u = 5.0;
    vec![
        // H = 1/(1 + s tau); U H/s = U (1/s - 1/(s + 1/tau)).
        rc(
            "rc_step",
            "5",
            Box::new(move |t| u * (1.0 - exp(-t / tau))),
            (u / (tau * tau), u / (tau * tau * tau)),
        ),
        // I = U / (s (R + s L)) = U/R (1/s - 1/(s + R/L)); 100 Ohm, 10 mH.
        Case {
            name: "rl_step",
            elements: "V1 in 0 5\nR1 in out 100\nL1 out 0 10m\n".to_owned(),
            column: "i(l1)",
            stop: 5e-4,
            h: 5e-7,
            exact: Box::new(move |t| u / 100.0 * (1.0 - exp(-t * 1e4))),
            m2: u / 100.0 * 1e8,
            m3: u / 100.0 * 1e12,
        },
        // Input k/s^2, k = 1000 V/s: k (1/s^2 - tau/s + tau/(s + 1/tau)).
        rc(
            "rc_ramp",
            "PWL(0 0 10m 10)",
            Box::new(move |t| 1e3 * (t - tau + tau * exp(-t / tau))),
            (1e3 / tau, 1e3 / (tau * tau)),
        ),
        // Input U w/(s^2 + w^2), 500 Hz, partial fractions:
        // U/(1 + (w tau)^2) (sin wt - w tau cos wt + w tau e^(-t/tau)).
        {
            let w = std::f64::consts::TAU * 500.0;
            let x = w * tau;
            let k = u / (1.0 + x * x);
            let m = |n: i32| {
                k * (1.0 + x * x).sqrt() * lohuwika_math::powi(w, n)
                    + k * x / lohuwika_math::powi(tau, n)
            };
            let exact = move |t: f64| k * (sin(w * t) - x * cos(w * t) + x * exp(-t / tau));
            rc("rc_sine", "SIN(0 5 500)", Box::new(exact), (m(2), m(3)))
        },
        // Complex poles -a +- j wd: U (1 - e^(-at) (cos wd t + a/wd sin wd t)).
        series_rlc("series_rlc_under", 400.0, 2e-5, |a, w0| {
            let wd = (w0 * w0 - a * a).sqrt();
            Box::new(move |t| 5.0 * (1.0 - exp(-a * t) * (cos(wd * t) + a / wd * sin(wd * t))))
        }),
        series_rlc("series_rlc_over", 5000.0, 2e-5, |a, w0| {
            two_real_poles(5.0, a, w0)
        }),
        // Double pole, R = 2 sqrt(L/C): U (1 - e^(-at) (1 + a t)).
        series_rlc("series_rlc_critical", 2000.0, 1e-5, |a, _| {
            Box::new(move |t| 5.0 * (1.0 - exp(-a * t) * (1.0 + a * t)))
        }),
        // Z = (s/C) / (s^2 + s/(R C) + 1/(L C)); I/s Z: I/(wd C) e^(-at) sin wd t, a = 1/(2 R C).
        // Energy state (sqrt(C) v, sqrt(L) i_L), end value i_L = I.
        {
            let (r, l, c, i) = (3e3, 1e-3, 1e-9_f64, 1e-3);
            let (w0, a) = (1.0 / (l * c).sqrt(), 1.0 / (2.0 * r * c));
            let wd = (w0 * w0 - a * a).sqrt();
            let end = (l / c).sqrt() * i;
            let (m2, m3) = free([[-2.0 * a, -w0], [w0, 0.0]], [0.0, end]);
            Case {
                name: "parallel_rlc_current_step",
                elements: "I1 0 out 1m\nR1 out 0 3000\nL1 out 0 1m\nC1 out 0 1n\n".to_owned(),
                column: "v(out)",
                stop: 2e-5,
                h: 1e-8,
                exact: Box::new(move |t| i / (wd * c) * exp(-a * t) * sin(wd * t)),
                m2,
                m3,
            }
        },
        // Equal stages: H = 1 / (s^2 tau^2 + 3 s tau + 1), so w0 = 1/tau, a = 1.5/tau.
        {
            let g = 1.0 / tau;
            let (m2, m3) = free([[-2.0 * g, g], [g, -g]], [u, u]);
            Case {
                name: "rc_ladder_2",
                elements: "V1 in 0 5\nR1 in a 1000\nC1 a 0 1u\nR2 a out 1000\nC2 out 0 1u\n"
                    .to_owned(),
                column: "v(out)",
                stop: 1e-2,
                h: 5e-6,
                exact: two_real_poles(u, 1.5 * g, g),
                m2,
                m3,
            }
        },
    ]
}

/// Cases that R1 of the ticket asks for.
const REQUIRED: [&str; 9] = [
    "rc_step",
    "rl_step",
    "rc_ramp",
    "rc_sine",
    "series_rlc_under",
    "series_rlc_over",
    "series_rlc_critical",
    "parallel_rlc_current_step",
    "rc_ladder_2",
];

fn missing(have: &[Case]) -> Vec<&'static str> {
    REQUIRED
        .into_iter()
        .filter(|r| !have.iter().any(|c| c.name == *r))
        .collect()
}

impl Case {
    fn netlist(&self) -> String {
        format!(
            "{}\n{}.options reltol={RELTOL} abstol={ABSTOL}\n\
             .tran {h} {} 0 {h} uic\n.end\n",
            self.name,
            self.elements,
            self.stop,
            h = self.h
        )
    }

    /// Largest error allowed at `t`: `docs/TESTING.md`, "Exact solutions".
    fn tolerance(&self, t: f64, want: f64) -> f64 {
        let h2 = self.h * self.h;
        RELTOL * want.abs() + ABSTOL + h2 / 2.0 * self.m2 + t * h2 / 12.0 * self.m3
    }

    /// Run and compare every row; the first one outside the tolerance is the error.
    fn check(&self) -> Result<(), String> {
        let mut s = Scratch::new();
        let net = s.write(&format!("{}.cir", self.name), &self.netlist());
        let r = cli(&["run", &net]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", self.name);
        let table = Table::parse(&r.out);
        let (time, got) = (table.col("time"), table.col(self.column));
        assert!(time.len() >= POINTS, "{}: {} points", self.name, time.len());
        for (&t, &got) in time.iter().zip(got.iter()) {
            let want = (self.exact)(t);
            let limit = self.tolerance(t, want);
            // Not `>`: NaN is an error too.
            if !((got - want).abs() <= limit) {
                return Err(format!(
                    "ANALYTIC: {}: t={t}, expected={want}, got={got}, tolerance={limit}",
                    self.name
                ));
            }
        }
        Ok(())
    }
}

mod analytic {
    use super::*;

    /// One test per case, so each is timed on its own.
    macro_rules! case_tests {
        ($($name:ident)*) => {$(
            #[test]
            fn $name() {
                let c = cases().into_iter().find(|c| c.name == stringify!($name));
                c.expect("case").check().unwrap_or_else(|e| panic!("{e}"));
            }
        )*};
    }
    case_tests! {
        rc_step rl_step rc_ramp rc_sine series_rlc_under series_rlc_over series_rlc_critical
        parallel_rlc_current_step rc_ladder_2
    }

    #[test]
    fn every_required_case_exists() {
        assert_eq!(missing(&cases()), Vec::<&str>::new());
        let mut less = cases();
        less.retain(|c| c.name != "rc_ramp");
        assert_eq!(missing(&less), ["rc_ramp"]);
    }

    #[test]
    fn detects_a_wrong_sign_in_every_formula() {
        for mut c in cases() {
            // Every exponent with the wrong sign.
            let right = std::mem::replace(&mut c.exact, Box::new(|_| 0.0));
            c.exact = Box::new(move |t| right(-t));
            let e = c.check().expect_err(c.name);
            assert!(e.starts_with(&format!("ANALYTIC: {}: t=", c.name)), "{e}");
            for part in [", expected=", ", got=", ", tolerance="] {
                assert!(e.contains(part), "{e}");
            }
        }
    }

    #[test]
    fn detects_one_percent_more_resistance_in_every_case() {
        for mut c in cases() {
            let change = |line: &str| {
                let (head, value) = line.rsplit_once(' ').expect("value");
                let r: f64 = value.parse().expect("plain number");
                format!("{head} {}", r * 1.01)
            };
            let lines: Vec<String> = c
                .elements
                .lines()
                .map(|l| {
                    if l.starts_with("R1 ") {
                        change(l)
                    } else {
                        l.to_owned()
                    }
                })
                .collect();
            c.elements = lines.join("\n") + "\n";
            c.check().expect_err(c.name);
        }
    }

    #[test]
    fn half_the_step_gives_a_quarter_of_the_step_error() {
        for mut c in cases() {
            let solver = |c: &Case| c.tolerance(c.stop, 1.0) - c.tolerance(0.0, 1.0);
            let wide = solver(&c);
            c.h /= 2.0;
            assert!((solver(&c) / wide - 0.25).abs() < 1e-6, "{}", c.name);
            c.check().unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test]
    fn testing_page_names_the_module() {
        let (text, base) = repo_doc("docs/TESTING.md");
        assert!(text.contains("crates/lohuwika-cli/tests/analytic.rs"));
        assert_eq!(broken_links(&text, &base), Vec::<String>::new());
        let broken = text.replace("](WORKFLOW.md", "](WORKFLOWS.md");
        assert!(!broken_links(&broken, &base).is_empty());
    }
}
