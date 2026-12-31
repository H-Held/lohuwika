// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Reading a tolerance table (`docs/api/comm-tolerance.md`); wrong rows with their codes are
//! in `lohuwika-libcheck/tests/comm.rs`.

use super::*;

const HEAD: &str = "comm_format = \"0.1\"\n";

fn row(protocol: &str, mode: &str, keys: &str) -> String {
    format!("[[tolerance]]\nprotocol = \"{protocol}\"\nmode = \"{mode}\"\n{keys}\n")
}

fn table(rows: &str) -> (Tolerances, Vec<(String, String)>) {
    let doc = crate::toml::parse(&format!("{HEAD}{rows}")).expect("TOML");
    let mut d = Diagnostics::new();
    let t = read(&doc, "t.toml", &mut d);
    let items = d.items().iter();
    let messages = items
        .map(|i| (i.code.to_string(), i.message.clone()))
        .collect();
    (t, messages)
}

const LIMIT: &str = "unit = \"%\"\nlimit = 4\nsource = \"book\"";

#[test]
fn a_mode_and_its_aliases_are_found_without_case() {
    let rows = row("uart", "8N1", &format!("also = [\"8E1\"]\n{LIMIT}"));
    let (t, messages) = table(&(rows + &row("spi", "mode0", LIMIT)));
    assert_eq!(messages, []);
    let (found, name) = t.find("UART", "8e1").expect("alias");
    assert_eq!((found.mode.as_str(), name), ("8N1", "8E1"));
    assert_eq!(t.known(), "uart: 8N1, 8E1; spi: mode0");
    // A mode belongs to its protocol only.
    assert!(t.find("spi", "8N1").is_none());
    assert!(t.find("uart", "7N1").is_none());
}

#[test]
fn a_status_replaces_the_limit_and_missing_needs_no_source() {
    let rows = row("a", "m", "unit = \"Hz\"\nstatus = \"missing\"")
        + &row("a", "p", "unit = \"%\"\nstatus = \"part\"\nsource = \"s\"")
        + &row("a", "v", &format!("{LIMIT}\nverified = false"));
    let (t, messages) = table(&rows);
    assert_eq!(messages, []);
    let got: Vec<(Limit, &str, bool)> =
        t.0.iter()
            .map(|r| (r.limit, r.unit.name(), r.verified))
            .collect();
    assert_eq!(
        got,
        [
            (Limit::Missing, "Hz", true),
            (Limit::Part, "%", true),
            (Limit::Value(4.0), "%", false),
        ]
    );
}

#[test]
fn a_wrong_row_is_left_out_and_the_others_stay() {
    let limit = "`limit` in tolerance `a bad` must be above 0";
    let bad: [(&str, &[(&str, &str)]); 6] = [
        (
            "unit = \"ms\"\nlimit = 4\nsource = \"s\"",
            &[(
                "E0007",
                "`unit` in tolerance `a bad` must be one of `%`, `Hz`, found `ms`",
            )],
        ),
        (
            "unit = \"%\"\nlimit = 0\nsource = \"s\"",
            &[("E0006", limit)],
        ),
        (
            "unit = \"%\"\nlimit = inf\nsource = \"s\"",
            &[("E0006", limit)],
        ),
        (
            "unit = \"%\"\nlimit = 4\nhard_limit = -1\nsource = \"s\"",
            &[("E0006", "`hard_limit` in tolerance `a bad` must be above 0")],
        ),
        (
            "unit = \"%\"\nlimit = 4\nsource = \"  \"",
            &[("E0005", "missing key `source` in tolerance `a bad`")],
        ),
        // Without a valid `status` the row also needs a `limit`.
        (
            "unit = \"%\"\nstatus = \"unknown\"\nsource = \"s\"",
            &[
                (
                    "E0007",
                    "`status` in tolerance `a bad` must be one of `missing`, `part`, found \
                     `unknown`",
                ),
                ("E0005", "missing key `limit` in tolerance `a bad`"),
            ],
        ),
    ];
    for (keys, want) in bad {
        let (t, messages) = table(&(row("a", "bad", keys) + &row("a", "good", LIMIT)));
        let modes: Vec<&str> = t.0.iter().map(|r| r.mode.as_str()).collect();
        assert_eq!(modes, ["good"], "{keys}");
        let want: Vec<(String, String)> = want
            .iter()
            .map(|(c, m)| ((*c).to_owned(), (*m).to_owned()))
            .collect();
        assert_eq!(messages, want, "{keys}");
    }
}
