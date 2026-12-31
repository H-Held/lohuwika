// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Identity of a part (SPEC section 4).

use super::sanitize_name;
use crate::part::testing::{changed, changed_in, one_error, valid};

#[test]
fn a_suggested_name_replaces_every_other_byte() {
    assert_eq!(sanitize_name("My-Part 2", false), "my_part_2");
    assert_eq!(sanitize_name("a - b", false), "a___b");
    assert_eq!(sanitize_name("a - b", true), "a_b");
    // Two bytes of one character give two `_` without collapsing.
    assert_eq!(sanitize_name("\u{e9}x", false), "__x");
    assert_eq!(sanitize_name("\u{e9}x", true), "_x");
}

#[test]
fn id_version_and_category_are_checked() {
    for (from, to, code, message) in [
        (
            "generic_valid_minimal",
            "BC547",
            "E0010",
            "invalid part id `BC547`",
        ),
        (
            "version = \"0.1.0\"",
            "version = \"0.1\"",
            "E0014",
            "invalid version `0.1`",
        ),
        (
            "category = \"test/valid\"",
            "category = \"test//valid\"",
            "E0012",
            "category `test//valid` is not valid",
        ),
    ] {
        one_error(&changed(from, to), code, message);
    }
}

/// `PART` with `source` as the keys of `[part.source]`.
fn source(keys: &str) -> String {
    changed(
        "kind = \"estimate\"\ntitle = \"Validator test fixture\"",
        keys,
    )
}

#[test]
fn a_kind_of_source_has_its_required_keys() {
    valid(&source("kind = \"standard\"\ntitle = \"t\""));
    for (keys, message) in [
        ("kind = \"estimate\"", "source is missing `title`"),
        (
            "kind = \"estimate\"\ntitle = \"  \"",
            "source is missing `title`",
        ),
        ("title = \"t\"", "source is missing `kind`"),
        (
            "kind = \"datasheet\"\ntitle = \"t\"",
            "source is missing `vendor` (required for kind `datasheet`)",
        ),
        (
            "kind = \"application_note\"\ntitle = \"t\"",
            "source is missing `vendor` (required for kind `application_note`)",
        ),
        (
            "kind = \"measurement\"\ntitle = \"t\"",
            "source is missing `date` (required for kind `measurement`)",
        ),
        (
            "kind = \"spice_model\"\ntitle = \"t\"\nvendor = \"v\"",
            "source is missing `model_license` (required for kind `spice_model`)",
        ),
    ] {
        one_error(&source(keys), "E0020", message);
    }
}

#[test]
fn a_model_license_belongs_to_a_spice_model() {
    one_error(
        &source("kind = \"estimate\"\ntitle = \"t\"\nmodel_license = \"MIT\""),
        "E0004",
        "key `model_license` is not allowed in [part.source] with kind `estimate`",
    );
}

#[test]
fn a_source_date_is_an_iso_date() {
    let dated = |d: &str| {
        source(&format!(
            "kind = \"measurement\"\ntitle = \"t\"\ndate = \"{d}\""
        ))
    };
    valid(&dated("2026-11-27"));
    one_error(
        &dated("27.11.2026"),
        "E0006",
        "`date` in [part.source] must be an ISO date YYYY-MM-DD",
    );
}

/// `source(keys)` with another quality.
fn quality(quality: &str, keys: &str) -> String {
    changed_in(
        &source(keys),
        "quality = \"draft\"",
        &format!("quality = \"{quality}\""),
    )
}

#[test]
fn a_better_quality_names_all_that_is_missing() {
    one_error(
        &quality("datasheet", "kind = \"estimate\"\ntitle = \"t\""),
        "E0022",
        "quality `datasheet` requires source.kind = \"datasheet\", \"application_note\" or \
         \"standard\", source.vendor, source.revision, source.section",
    );
    one_error(
        &quality("measured", "kind = \"estimate\"\ntitle = \"t\""),
        "E0022",
        "quality `measured` requires source.kind = \"measurement\", source.date",
    );
}

#[test]
fn a_standard_needs_no_vendor() {
    valid(&quality(
        "datasheet",
        "kind = \"standard\"\ntitle = \"t\"\nrevision = \"1\"\nsection = \"2\"",
    ));
    valid(&quality(
        "measured",
        "kind = \"measurement\"\ntitle = \"t\"\ndate = \"2026-11-27\"",
    ));
}
