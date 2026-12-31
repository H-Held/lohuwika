// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Format rules of SPEC section 13.3. Lines and columns are counted by hand.

use super::*;

/// Loads `text` from a temporary file; `name` is unique per test case.
fn load(name: &str, text: &str) -> (Rc<CsvTable>, Diagnostics, String) {
    let path = std::env::temp_dir().join(format!("lohuwika-csv-{}-{name}", std::process::id()));
    std::fs::write(&path, text).expect("write data file");
    let path = path.to_string_lossy().into_owned();
    let mut d = Diagnostics::new();
    let t = load_csv(&path, "d.csv", &mut d);
    std::fs::remove_file(&path).expect("remove data file");
    (t, d, path)
}

/// The single diagnostic of a rejected file.
fn rejected(name: &str, text: &str) -> (&'static str, usize, usize, String) {
    let (t, d, _) = load(name, text);
    assert!(!t.ok, "{text:?} must be rejected");
    assert_eq!(d.items().len(), 1, "{text:?}: {:?}", d.items());
    let i = &d.items()[0];
    let code = crate::diag::find_code(&i.code).expect("known code").code;
    (code, i.loc.line, i.loc.col, i.message.clone())
}

#[test]
fn comments_blank_lines_and_a_byte_order_mark_keep_the_line_numbers() {
    let text = "\u{feff}# Source: x\r\n\r\n x , y_2\r\ns,A\r\n0, -1.5e-3\r\n# c\r\n1,+2\r\n";
    let (t, d, path) = load("good", text);
    assert!(t.ok, "{:?}", d.items());
    assert_eq!((t.header_line, t.unit_line), (3, 4));
    assert_eq!(t.row_lines, [5, 7]);
    assert_eq!(t.columns, [vec![0.0, 1.0], vec![-0.0015, 2.0]]);
    assert!(!d.csv.without_source.contains_key(&path));
}

#[test]
fn a_header_cell_must_be_a_new_lower_case_name() {
    assert_eq!(
        rejected("bad_name", "x,Y\ns,A\n0,1\n1,2\n"),
        ("E0091", 1, 3, "column name `Y` is not a valid name".into())
    );
    assert_eq!(
        rejected("empty_name", "x,\ns,A\n0,1\n1,2\n"),
        ("E0091", 1, 3, "column name `` is not a valid name".into())
    );
    assert_eq!(
        rejected("twice", "x, x\ns,A\n0,1\n1,2\n"),
        ("E0091", 1, 4, "column name `x` appears twice".into())
    );
}

#[test]
fn the_second_line_must_hold_known_units() {
    assert_eq!(
        rejected("no_units", "x,y\n0,1\n1,2\n"),
        (
            "E0091",
            2,
            1,
            "the second line must hold units, found a number".into()
        )
    );
    assert_eq!(
        rejected("unit", "x,y\ns,Amp\n0,1\n1,2\n"),
        ("E0030", 2, 3, "unknown unit `Amp`".into())
    );
}

#[test]
fn every_row_has_one_cell_per_column() {
    assert_eq!(
        rejected("short_units", "x,y\ns\n"),
        ("E0091", 2, 1, "row has 1 cells, the header has 2".into())
    );
    assert_eq!(
        rejected("long_row", "x,y\ns,A\n0,1\n1,2,\n"),
        ("E0091", 4, 1, "row has 3 cells, the header has 2".into())
    );
}

#[test]
fn a_semicolon_is_reported_at_its_column() {
    assert_eq!(
        rejected("semicolon", "x,y\ns,A\n0;1\n"),
        (
            "E0091",
            3,
            2,
            "quotes and semicolons are not allowed in data files".into()
        )
    );
}

#[test]
fn a_data_cell_is_a_plain_finite_number() {
    for (k, cell) in ["inf", "nan", "0x1", "1k", "", "1e+"].iter().enumerate() {
        assert_eq!(
            rejected(&format!("cell{k}"), &format!("x,y\ns,A\n0,1\n1,{cell}\n")),
            ("E0091", 4, 3, format!("`{cell}` is not a plain number"))
        );
    }
    assert_eq!(
        rejected("large", "x,y\ns,A\n0,1\n1,1e309\n"),
        ("E0091", 4, 3, "`1e309` is too large".into())
    );
}

#[test]
fn a_table_needs_names_units_and_two_rows() {
    for (name, text) in [("empty", ""), ("only_names", "# c\nx,y\n")] {
        assert_eq!(
            rejected(name, text),
            (
                "E0091",
                1,
                1,
                "data file needs a line of column names and a line of units".into()
            )
        );
    }
    // One row is too few (reported at the unit line), two pass.
    assert_eq!(
        rejected("one_row", "x,y\ns,A\n0,1\n"),
        (
            "E0091",
            2,
            1,
            "data file needs at least two data rows".into()
        )
    );
    assert!(load("two_rows", "x,y\ns,A\n0,1\n1,2\n").0.ok);
}

#[test]
fn a_falling_first_column_is_reported_at_load_time_but_the_table_stays_usable() {
    let (t, d, _) = load("falling", "x,y\ns,A\n2,1\n1,2\n");
    assert!(t.ok);
    let i = &d.items()[0];
    assert_eq!(
        (i.loc.line, i.message.as_str()),
        (
            4,
            "column `x` is not strictly increasing (2 is followed by 1)"
        )
    );
}

#[test]
fn the_source_comment_needs_a_text() {
    assert_eq!(no_source("# Source: x\na"), None);
    // An empty text is named at its line, unless a later line gives one.
    assert_eq!(no_source("a\n #Source:  \n# Source:"), Some(2));
    assert_eq!(no_source("# Source:\n# Source: y"), None);
    assert_eq!(no_source("# source: x\nSource: y"), Some(1));
}
