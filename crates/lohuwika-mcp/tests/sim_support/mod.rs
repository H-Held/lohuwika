// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Helpers of the simulation tool tests (LoHuWiKa#025): the real `lohuwika`, the RC project.
#![allow(dead_code, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The `lohuwika` binary of this workspace, built once per test binary in the same profile.
pub fn real_lohuwika() -> PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        if let Some(b) = std::env::var_os("LOHUWIKA_TEST_BIN") {
            return PathBuf::from(b);
        }
        // CARGO_TARGET_TMPDIR is <target>/tmp; the profile is in the path of this binary.
        let target = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .parent()
            .unwrap()
            .to_owned();
        let exe = std::env::current_exe().unwrap();
        let release = exe.components().any(|c| c.as_os_str() == "release");
        let profile = target.join(if release { "release" } else { "debug" });
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let mut c = Command::new(cargo);
        c.args([
            "build",
            "--locked",
            "-p",
            "lohuwika-cli",
            "--bin",
            "lohuwika",
        ])
        .arg("--target-dir")
        .arg(&target)
        .current_dir(env!("CARGO_MANIFEST_DIR"));
        if release {
            c.arg("--release");
        }
        let st = c.status().unwrap();
        assert!(st.success(), "cargo build of lohuwika failed");
        let bin = profile.join(format!("lohuwika{}", std::env::consts::EXE_SUFFIX));
        assert!(bin.is_file(), "{}", bin.display());
        bin
    })
    .clone()
}

const TESTS: &str = r#"# Two tests of the RC low pass (tau 1 ms): one passes, one fails.
[[tests]]
name = "settles high"
run = { analysis = "tran", stop = "5 ms" }
expect = [{ probe = "v(/out)", at = "2.5 ms", min = "4.5 V" }]

[[tests]]
name = "too fast"
run = { analysis = "tran", stop = "5 ms" }
expect = [{ probe = "v(/out)", at = "1 ms", min = "4 V" }]
"#;

/// Copy of `examples/kicad-rc` and its project file in `dir/rc`; `edit` changes the schematic.
pub fn project(dir: &Path, edit: &dyn Fn(String) -> String) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/kicad-rc");
    let p = dir.join("rc");
    std::fs::create_dir_all(&p).unwrap();
    for f in ["rc.kicad_pro", "rc.kicad_pcb"] {
        std::fs::copy(src.join(f), p.join(f)).unwrap();
    }
    let sch = std::fs::read_to_string(src.join("rc.kicad_sch")).unwrap();
    std::fs::write(p.join("rc.kicad_sch"), edit(sch)).unwrap();
    std::fs::write(p.join("rc.lohuwika.toml"), TESTS).unwrap();
    p.join("rc.kicad_pro")
}

/// Schematic with a run far above the 60 s limit of the tools on every machine (8 minutes or
/// more; `.tran 1u 200 0 1u` took only 50 s on a fast one).
pub fn long_run(s: String) -> String {
    assert_eq!(s.matches(".tran 10u 5m").count(), 1);
    s.replace(".tran 10u 5m", ".tran 1u 2000 0 1u")
}
