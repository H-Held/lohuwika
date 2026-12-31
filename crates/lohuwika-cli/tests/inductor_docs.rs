// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#109: links of `docs/parts/inductors.md` (C10, C13).

use crate::support;

use support::{broken_links, repo_doc};

#[test]
fn c10_inductor_doc_links_exist() {
    let (text, base) = repo_doc("docs/parts/inductors.md");
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    for c in [
        "drum_unshielded",
        "drum_shielded",
        "toroid",
        "gapped_ferrite",
        "pot_core",
        "coupled",
        "thin_film_chip",
        "multilayer_chip",
        "ferrite_bead",
        "pcb_spiral",
    ] {
        assert!(text.contains(&format!("| `{c}` |")), "no table row for {c}");
    }
}

#[test]
fn c13_broken_link_is_found_and_named() {
    let (text, base) = repo_doc("docs/parts/inductors.md");
    let broken = text.replace(
        "parts/generic_inductor_toroid.toml",
        "parts/generic_inductor_toroidd.toml",
    );
    assert_eq!(
        broken_links(&broken, &base),
        ["../../library/parts/generic_inductor_toroidd.toml"]
    );
}
