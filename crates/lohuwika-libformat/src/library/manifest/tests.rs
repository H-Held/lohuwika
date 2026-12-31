// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `library.toml` of SPEC section 2: names, licence, parts and dependencies.

use std::path::PathBuf;

use crate::diag::Diagnostics;
use crate::library::LibrarySet;

const BASE: &str = "format_version = \"0.1\"\n[library]\nname = \"a\"\nversion = \"1.2.0\"\n\
                    description = \"d\"\nlicense = \"CC0-1.0\"\nparts = []\n";

/// Loads `manifest` as `a`, beside an optional dependency `b` of version 1.2.0; the errors and
/// warnings as `(code, message)`.
fn load(name: &str, manifest: &str) -> Vec<(String, String)> {
    let root: PathBuf =
        std::env::temp_dir().join(format!("lohuwika-manifest-{}-{name}", std::process::id()));
    for (folder, text) in [
        ("a", manifest.to_string()),
        ("b", BASE.replace("\"a\"", "\"b\"")),
    ] {
        std::fs::create_dir_all(root.join(folder)).expect("folder");
        std::fs::write(root.join(folder).join("library.toml"), text).expect("manifest");
    }
    let mut d = Diagnostics::new();
    let path = root.join("a/library.toml");
    LibrarySet::new().load(&mut d, &path.to_string_lossy(), "library.toml");
    std::fs::remove_dir_all(&root).expect("remove");
    d.items()
        .iter()
        .map(|i| (i.code.to_string(), i.message.clone()))
        .collect()
}

fn one(name: &str, manifest: &str, code: &str, message: &str) {
    assert_eq!(
        load(name, manifest),
        [(code.to_string(), message.to_string())]
    );
}

#[test]
fn name_version_and_licence_are_checked() {
    assert_eq!(load("good", BASE), []);
    one(
        "name",
        &BASE.replace("\"a\"", "\"A1\""),
        "E0012",
        "library name `A1` is not valid",
    );
    one(
        "version",
        &BASE.replace("1.2.0", "1.2"),
        "E0014",
        "invalid version `1.2`",
    );
    one(
        "licence",
        &BASE.replace("CC0-1.0", "MIT"),
        "E0021",
        "licence `MIT` is not accepted for a part library",
    );
}

#[test]
fn a_listed_file_must_exist_and_a_pattern_should_match() {
    one(
        "file",
        &BASE.replace("parts = []", "parts = [\"no.toml\"]"),
        "E0002",
        "file `no.toml` listed in `parts` does not exist",
    );
    one(
        "glob",
        &BASE.replace("parts = []", "parts = [\"parts/*.toml\"]"),
        "W0120",
        "pattern `parts/*.toml` matches no part file",
    );
}

#[test]
fn a_dependency_must_have_the_stated_name_and_version() {
    let dependency = |name: &str, version: &str| {
        format!(
            "{BASE}[[dependencies]]\nname = \"{name}\"\npath = \"../b\"\nversion = \"{version}\"\n"
        )
    };
    assert_eq!(load("dep", &dependency("b", "^1.2.0")), []);
    one(
        "dep_name",
        &dependency("c", "^1.2.0"),
        "E0121",
        "dependency `c` points to library `b`",
    );
    one(
        "dep_low",
        &dependency("b", ">1.2.0"),
        "E0122",
        "dependency `b` requires version `>1.2.0`, found 1.2.0",
    );
    one(
        "dep_req",
        &dependency("b", "latest"),
        "E0014",
        "invalid version requirement `latest`",
    );
}
