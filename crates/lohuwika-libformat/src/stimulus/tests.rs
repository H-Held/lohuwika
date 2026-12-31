// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The stimulus modes of SPEC section 6.3 and their messages.

use super::*;

fn error(text: &str) -> (&'static str, String) {
    let e = parse(text).expect_err(text);
    (e.code, e.message)
}

#[test]
fn a_spice_suffix_scales_a_number() {
    // Exact: the suffix is added to the decimal exponent before parsing.
    for (text, want) in [
        ("2f", 2e-15),
        ("2p", 2e-12),
        ("2n", 2e-9),
        ("2u", 2e-6),
        ("2M", 2e-3),
        ("2k", 2e3),
        ("2MEG", 2e6),
        ("2g", 2e9),
        ("2t", 2e12),
        ("10us", 1e-5),
        ("1.5e3k", 1.5e6),
        ("-.5m", -5e-4),
        ("+3.V", 3.0),
    ] {
        assert_eq!(number(text), Some(want), "{text}");
    }
}

#[test]
fn text_that_is_no_finite_number_gives_none() {
    for text in [
        "",
        "+",
        ".",
        "e3",
        "1k2",
        "1 ",
        "1mil",
        "1e308k",
        "inf",
        "1e99999999999",
    ] {
        assert_eq!(number(text), None, "{text:?}");
    }
}

#[test]
fn commas_quotes_and_spaces_around_equals_separate_the_words() {
    assert_eq!(
        parse("PWL file = \"my data.csv\", col='U 1'"),
        Ok(Mode::Pwl {
            file: "my data.csv".into(),
            column: Some("U 1".into())
        })
    );
    assert_eq!(
        parse("sine 1,2,3"),
        Ok(Mode::Sine {
            offset: 1.0,
            amplitude: 2.0,
            frequency: 3.0,
            phase: 0.0
        })
    );
    assert_eq!(
        parse("Profile Gusty_Wind"),
        Ok(Mode::Profile("gusty_wind".into()))
    );
}

#[test]
fn an_unfinished_quote_or_pair_is_rejected() {
    assert_eq!(error("pwl file=\"a"), ("E0270", "quote without end".into()));
    for text in ["pwl file=", "=a.csv pwl", "pwl file==a"] {
        assert_eq!(
            error(text),
            ("E0270", "expected key=value".into()),
            "{text}"
        );
    }
}

#[test]
fn a_text_without_mode_lists_the_modes() {
    assert_eq!(
        error("  "),
        (
            "E0270",
            "no stimulus mode; modes: constant, steps, ramp, pwl, sine, profile, random".into()
        )
    );
}

#[test]
fn wrong_arguments_name_the_mode_and_its_usage() {
    let ramp = "ramp <v_from> <v_to> <t_start> <t_end>";
    let sine = "sine <offset> <amplitude> <freq_Hz> [phase_deg]";
    let pwl = "pwl file=<csv> [col=<name>]";
    let steps = "steps <t0>:<v0> <t1>:<v1> ...";
    for (text, why, usage) in [
        ("ramp 0 1 2", "ramp: 3 values given", ramp),
        ("sine 0 1 1 0 0", "sine: 5 values given", sine),
        ("sine 0 1 0", "sine: the frequency must be positive", sine),
        ("sine 0 x 1", "sine: 'x' is not a finite number", sine),
        ("sine 0 1 1 f=2", "sine: unknown key 'f'", sine),
        ("pwl file=a file=b", "pwl: key 'file' given twice", pwl),
        ("pwl col=x", "pwl: no file", pwl),
        ("pwl file=''", "pwl: no file", pwl),
        ("pwl a.csv file=a.csv", "pwl: unexpected 'a.csv'", pwl),
        ("steps", "steps: no step given", steps),
        ("steps 0:1 5", "steps: '5' is not <time>:<value>", steps),
        ("profile a b", "profile: 2 names given", "profile <name>"),
        (
            "profile 1a",
            "profile: '1a' is not a profile name",
            "profile <name>",
        ),
    ] {
        let message = format!("{why}; expected {usage}");
        assert_eq!(error(text), ("E0270", message), "{text}");
    }
}

#[test]
fn times_must_strictly_increase() {
    assert_eq!(
        error("steps 0:1 0:2"),
        ("E0269", "steps: time not increasing".into())
    );
    assert_eq!(
        error("ramp 0 1 2 2"),
        ("E0269", "ramp: t_end <= t_start".into())
    );
    assert!(parse("ramp 0 1 2 2.001").is_ok());
}

#[test]
fn random_takes_sigma_zero_but_no_negative_sigma_seed_or_bandwidth() {
    assert_eq!(
        parse("random 1 0 10 seed=0"),
        Ok(Mode::Random {
            mean: 1.0,
            sigma: 0.0,
            bandwidth: 10.0,
            seed: 0
        })
    );
    let usage = "expected random <mean> <sigma> <bandwidth_Hz> seed=<n>";
    for (text, why) in [
        ("random 1 -1 10 seed=1", "sigma must not be negative"),
        ("random 1 1 0 seed=1", "the bandwidth must be positive"),
        (
            "random 1 1 10 seed=-1",
            "seed '-1' is not a whole number from 0 on",
        ),
        (
            "random 1 1 10 seed=1.5",
            "seed '1.5' is not a whole number from 0 on",
        ),
    ] {
        let message = format!("random: {why}; {usage}");
        assert_eq!(error(text), ("E0270", message), "{text}");
    }
}
