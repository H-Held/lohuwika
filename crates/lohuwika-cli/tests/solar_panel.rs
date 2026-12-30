// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Part `generic_solar_panel` (LoHuWiKa#236): `src236_cNN` is check CNN of the ticket.
//! Reference values: `data/solar_panel/reference.py`.

use crate::balance;
use crate::part_file;
use crate::support;

use balance::{broken, closes, detected, every_row, into, kcl, probes, Checked, OPEN};
use part_file::{close, finite, reference, run, signal, table, value, Case, PartFile};
use support::{cli, Table, ROOT};

const FILE: &str = "sources/generic_solar_panel.toml";
const DARK: &str = ".stim X1 shade_3 constant 0";

/// Value of the reference at `at`.
fn want(at: &str) -> f64 {
    value(&reference("solar_panel"), at)
}

/// The module with a voltage from 0 to `top` V within 1 s, steps of `top` / 1000.
fn sweep(settings: &str, lines: &str, top: f64) -> String {
    format!(
        "V1 a 0 PWL(0 0 1 {top})\nX1 a 0 generic_solar_panel {settings}\n{lines}\n.tran 1m 1 0 1m"
    )
}

/// The module at a fixed voltage.
fn fixed(settings: &str, lines: &str, volts: f64) -> String {
    format!("V1 a 0 {volts}\nX1 a 0 generic_solar_panel {settings}\n{lines}\n.tran 1m 10m")
}

/// Values of a sweep.
struct Curve {
    voc: f64,
    isc: f64,
    /// Row of the maximum power point.
    best: usize,
    table: Table,
}

impl Curve {
    fn new(settings: &str, lines: &str, top: f64) -> Self {
        let table = table(&sweep(settings, lines, top));
        finite(&table);
        let (v, i) = (table.col("s(x1.v_mod)"), table.col("s(x1.i_mod)"));
        let k = i.iter().position(|i| *i <= 0.0).expect("open circuit");
        let voc = v[k - 1] + (v[k] - v[k - 1]) * i[k - 1] / (i[k - 1] - i[k]);
        let p = table.col("s(x1.p_mod)");
        let best = (0..p.len()).max_by(|a, b| p[*a].total_cmp(&p[*b]));
        Self {
            voc,
            isc: i[0],
            best: best.expect("row"),
            table,
        }
    }

    /// Value of the signal `name` at the maximum power point.
    fn at_best(&self, name: &str) -> f64 {
        self.table.col(&format!("s(x1.{name})"))[self.best]
    }

    /// Against the case `case` of the reference; the sweep has steps of 40 mV.
    fn like(&self, case: &str) {
        close(self.voc, want(&format!("/{case}/voc")), 1e-4);
        close(self.isc, want(&format!("/{case}/isc")), 1e-4);
        close(self.at_best("p_mod"), want(&format!("/{case}/pmp")), 1e-4);
        close(self.at_best("v_mod"), want(&format!("/{case}/vmp")), 5e-3);
        assert_eq!(self.at_best("n_bypass"), want(&format!("/{case}/n_bypass")));
    }
}

#[test]
fn src236_c01_the_part_is_in_the_library() {
    let text = std::fs::read_to_string(format!("{ROOT}/library/parts/{FILE}")).expect("part");
    assert!(text.contains("\nid = \"generic_solar_panel\"\n"));
    assert!(text.contains("\nquality = \"draft\"\n"));
    let id = "generic_solar_panel";
    let r = cli(&["library-test", &format!("{ROOT}/library"), "--part", id]);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.out);
    let last = "library-test: 5 passed, 0 failed, 0 parts skipped, 0 parts without test";
    assert_eq!(r.out.lines().last(), Some(last));
}

#[test]
fn src236_c31_standard_conditions() {
    let c = Curve::new("", "", 40.0);
    close(c.voc, 37.0, 5e-3);
    close(c.isc, 9.0, 5e-3);
    close(c.at_best("p_mod"), 30.0 * 8.3, 0.02);
    close(c.at_best("v_mod"), 30.0, 0.03);
    c.like("stc");
}

#[test]
fn src236_c32_one_fifth_of_the_light() {
    let c = Curve::new("", ".stim X1 irradiance constant 200", 40.0);
    close(c.isc, 9.0 * 0.2, 0.01);
    c.like("light_200");
}

#[test]
fn src236_c33_cell_temperature() {
    let c = Curve::new("", ".stim X1 cell_temp constant 50", 40.0);
    close(c.isc, 9.0 * (1.0 + 0.0005 * 25.0), 5e-3);
    c.like("hot_50");
    let c = Curve::new("", ".stim X1 cell_temp constant -10", 45.0);
    close(c.voc, want("/cold_10/voc"), 1e-4);
    close(c.at_best("p_mod"), want("/cold_10/pmp"), 1e-4);
}

#[test]
fn src236_c34_values_that_do_not_fit_each_other() {
    let rs = "series_resistance_from_vmp_and_imp_not_negative";
    for (set, limit) in [
        ("vmp=38", "vmp_below_voc"),
        ("vmp=37", "vmp_below_voc"),
        ("imp=9.5", "imp_below_isc"),
        ("n_ideality=2", rs),
    ] {
        let r = run(&fixed(set, "", 10.0));
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
        let text = format!(
            "error[E1472]: generic_solar_panel: limit '{limit}': min must not be above max\n"
        );
        assert!(r.err.contains(&format!("/library/parts/{FILE}:")));
        assert!(r.err.ends_with(&text), "{}", r.err);
        assert_eq!(r.err.lines().count(), 1, "{}", r.err);
    }
}

#[test]
fn src236_c35_no_light_no_power() {
    for set in ["", "+shading"] {
        let t = table(&sweep(set, ".stim X1 irradiance constant 0", 40.0));
        let (i, p) = (t.col("s(x1.i_mod)"), t.col("s(x1.p_mod)"));
        assert!(i[0].abs() <= 1e-9, "{}", i[0]);
        assert!(p.iter().all(|p| *p <= 1e-6));
        // Forward bias: the dark diodes take current.
        assert!(*i.last().expect("row") < -1.0);
        assert!(t.col("s(x1.efficiency)").iter().all(|e| *e == 0.0));
    }
}

#[test]
fn src236_c36_one_dark_substring() {
    let full = Curve::new("", "", 40.0);
    let c = Curve::new("+shading", DARK, 40.0);
    let share = c.at_best("p_mod") / full.at_best("p_mod");
    assert!((0.60..=0.67).contains(&share), "{share}");
    assert_eq!(c.at_best("n_bypass"), 1.0);
    c.like("one_dark");
    let half = Curve::new("+shading", ".stim X1 shade_3 constant 0.5", 40.0);
    half.like("one_half");
}

/// Without the feature the shade has no effect.
#[test]
fn shade_needs_the_feature() {
    Curve::new("", DARK, 40.0).like("stc");
}

#[test]
fn src236_c37_shading_without_shade() {
    let (full, c) = (Curve::new("", "", 40.0), Curve::new("+shading", "", 40.0));
    let (v, n) = (c.table.col("s(x1.v_mod)"), c.table.col("s(x1.n_bypass)"));
    assert!(v.iter().zip(n).all(|(v, n)| *v > 30.0 || *n == 0.0));
    let amps = |c: &Curve| c.table.col("s(x1.i_mod)").to_vec();
    for (a, b) in amps(&full).iter().zip(amps(&c)) {
        assert!((a - b).abs() <= 0.01 * a.abs().max(0.01), "{a}, {b}");
    }
}

#[test]
fn src236_c38_efficiency() {
    let t = table(&fixed("", "", 30.0));
    let p = t.col("s(x1.p_mod)")[0];
    close(p, 30.0 * 8.3, 5e-3);
    close(
        t.col("s(x1.efficiency)")[0],
        p / (1000.0 * 1.6) * 100.0,
        5e-3,
    );
    close(t.col("s(x1.p_irr_in)")[0], 1600.0, 1e-9);
}

/// The currents of the single-diode model add up to `i_mod`, also in the shade.
#[test]
fn currents_add_up() {
    for (set, lines, volts) in [("", "", 30.0), ("", "", 35.0), ("+shading", "", 33.0)] {
        let t = table(&fixed(set, lines, volts));
        let at = |name: &str| t.col(&format!("s(x1.{name})"))[0];
        let sum = at("i_ph") - at("i_diode") - at("i_shunt");
        assert!((sum - at("i_mod")).abs() < 1e-5, "{sum}");
    }
    let t = table(&fixed("+shading", ".stim X1 shade_1 constant 0.4", 10.0));
    close(t.col("s(x1.i_ph)")[0], 9.0 * 2.4 / 3.0, 1e-9);
}

#[test]
fn src236_c55_no_bypass_without_the_feature() {
    for lines in ["", DARK] {
        let c = Curve::new("", lines, 40.0);
        assert!(c.table.col("s(x1.n_bypass)").iter().all(|n| *n == 0.0));
    }
}

/// The shipped day profile drives the module into a resistor.
#[test]
fn a_day_of_light() {
    let day = "X1 a 0 generic_solar_panel\nR1 a 0 4\n.stim X1 irradiance profile day_irradiance\n\
               .tran 60 86400";
    let t = table(day);
    finite(&t);
    let p = t.col("s(x1.p_mod)");
    assert!(p[0].abs() < 1e-6);
    let peak = p.iter().copied().fold(0.0, f64::max);
    assert!((100.0..250.0).contains(&peak), "{peak}");
}

fn at_10_ohms(set: &str, stim: &str) -> String {
    let probes = probes(&["p", "n"]);
    format!("X1 a 0 generic_solar_panel {set}\nR1 a 0 10\n{stim}\n{probes}\n.tran 1m 1")
}

/// Current of the module at `v` by bisection of the equation in the text of the part.
#[allow(clippy::disallowed_methods)] // std maths only for independent reference values
fn single_diode(c: &Case, v: f64, sun: f64, celsius: f64) -> f64 {
    let kelvin = celsius + 273.15;
    let cells = 3.0 * c.value("cells_per_substring");
    let slope = |kelvin: f64| c.value("n_ideality") * cells * 8.617_333_262e-5 * kelvin;
    let (voc, isc, shunt) = (c.value("voc"), c.value("isc"), c.value("r_sh"));
    let (vmp, imp, a) = (c.value("vmp"), c.value("imp"), slope(298.15));
    let ln_i0 = (isc - voc / shunt).ln() - voc / a - (-(-voc / a).exp()).ln_1p();
    let x = (isc - imp - vmp / shunt).ln() - ln_i0;
    let at_mpp = if x > 100.0 { x } else { x.exp().ln_1p() };
    let series = ((a * at_mpp - vmp) / imp).max(3e-9);
    let gap = c.value("eg") / (c.value("n_ideality") * 8.617_333_262e-5);
    let ln_i0 = ln_i0 + 3.0 * (kelvin / 298.15).ln() + gap * (1.0 / 298.15 - 1.0 / kelvin);
    let light = isc * sun / 1000.0 * (1.0 + c.value("tc_isc") * (celsius - 25.0));
    let open = |i: f64| {
        let u = v + i * series;
        light - (u / slope(kelvin) + ln_i0).exp() + ln_i0.exp() - u / shunt - i
    };
    let (mut low, mut high) = (-2.0 * isc, 2.0 * light + isc);
    for _ in 0..200 {
        let middle = 0.5 * (low + high);
        if open(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// The module gives power, no more than open-circuit voltage times short-circuit current, and its
/// current fulfils the equation of the single-diode model.
fn panel_rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["p", "n"], 1e-6, 10.0 * OPEN)?;
    let (v, into) = (t.col("v(a)"), into(t, "p"));
    every_row(t, "output power", |k| -v[k] * into[k] >= -1e-9)?;
    let k = v.len() - 1;
    let of = |name: &str| signal(t, name)[k];
    let shade = if c.has("shading") { of("shade_1") } else { 1.0 };
    // The bypass diodes let their saturation current through.
    let bypass = if c.has("shading") {
        c.value("i_s_bypass")
    } else {
        0.0
    };
    let want = single_diode(c, v[k], of("irradiance") * shade, of("cell_temp")) - bypass;
    let terms = [("simulated", -into[k]), ("single diode", -want)];
    closes("panel equation", &terms, 1e-5, 1e-8)
}

/// The rules of the runs at the limits find a wrong part.
#[test]
fn rules_detect_a_wrong_part() {
    let body = at_10_ohms("", ".stim X1 cell_temp constant 60");
    let c = PartFile::read(FILE).case(&body);
    panel_rules(&c, &table(&body)).expect("the shipped part");
    let old = "params = { r = \"{r_sh / 3}\" }\n\n[[model.elements]]\nname = \"Rseries2\"";
    let new = old.replace("r_sh", "0.9 * r_sh");
    let t = broken(FILE, old, &new, &body);
    detected(panel_rules(&c, &t), "panel equation");
}

/// One run per limit: 34 runs.
mod speed_medium {
    use super::*;

    /// The four module values have to fit each other: a limit of one of them comes with fitting others.
    #[test]
    fn src236_c03_every_limit_of_every_parameter_and_drive() {
        let others = [
            ("voc=1e0", "vmp=0.5 cells_per_substring=1"),
            ("voc=1.5e3", "vmp=1200 cells_per_substring=200 r_sh=100k"),
            ("vmp=5e-1", "voc=1 cells_per_substring=1"),
            ("vmp=1.4e3", "voc=1500 cells_per_substring=200 r_sh=100k"),
            ("isc=1e-3", "imp=0.92m r_sh=1meg"),
            ("imp=9.9e1", "isc=100 vmp=27"),
            ("cells_per_substring=2e2", "voc=370 vmp=300 r_sh=10k"),
            ("n_ideality=2e0", "vmp=27"),
            ("r_sh=1e1", "imp=5"),
        ];
        let mut used = std::cell::RefCell::new(Vec::new());
        let part = PartFile::read(FILE);
        let body = |set: &str, stim: &str| {
            let name = set.split(' ').next().unwrap_or("");
            let extra = others.iter().find(|(limit, _)| *limit == name);
            used.borrow_mut().extend(extra.map(|(limit, _)| *limit));
            let extra = extra.map_or("", |(_, extra)| extra);
            at_10_ohms(&format!("{set} {extra}"), stim)
        };
        let runs = part.checked_at_every_limit(body, panel_rules);
        assert_eq!(runs, 2 * (12 + 5));
        assert_eq!(used.get_mut().len(), others.len());
    }
}
