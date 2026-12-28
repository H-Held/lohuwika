// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Helpers of the router tests: fixtures in scratch folders, runs, checks.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

use lohuwika_route::{run, Options, Report, RouteError};

pub const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

/// Config that blocks the inner layers of the 4-layer boards.
pub const PLANES: &str = "[route.layers]\n\"In1.Cu\" = \"blocked\"\n\"In2.Cu\" = \"blocked\"\n";

pub fn fixture(name: &str) -> PathBuf {
    Path::new(FIXTURES).join(name)
}

/// Empty scratch directory of one test; removed on drop.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("lohuwika-route-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("scratch directory");
        Self(p)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Copy a fixture board (and its project file, if any) into the directory.
    pub fn copy(&self, name: &str) -> PathBuf {
        let to = self.0.join(name);
        fs::copy(fixture(name), &to).expect("copy fixture");
        let pro = fixture(name).with_extension("kicad_pro");
        if pro.is_file() {
            fs::copy(&pro, to.with_extension("kicad_pro")).expect("copy project");
        }
        to
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let to = self.0.join(name);
        fs::write(&to, text).expect("write file");
        to
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn route(o: &Options) -> Result<Report, RouteError> {
    let mut err = Vec::new();
    run(o, &mut err, &AtomicBool::new(false))
}

/// Route and return the report and the progress text.
pub fn route_text(o: &Options) -> (Result<Report, RouteError>, String) {
    let mut err = Vec::new();
    let r = run(o, &mut err, &AtomicBool::new(false));
    (r, String::from_utf8_lossy(&err).into_owned())
}

/// Own geometric DRC of a board: `Ok` when no violation and no unconnected net.
pub fn own_drc(board: &Path, config: Option<&Path>) -> Result<(), String> {
    let (v, u) = lohuwika_route::check::check_board(board, config).map_err(|e| e.to_string())?;
    if v.is_empty() && u.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} violations ({:?}), unconnected: {u:?}",
            v.len(),
            v.iter().take(3).map(|x| &x.what).collect::<Vec<_>>()
        ))
    }
}

/// Own clearance check only. Nets joined by zones on routing layers (filled by KiCad) look
/// unconnected to the own check, so boards with such zones use this one (LoHuWiKa#240).
pub fn own_clearance(board: &Path) -> Result<(), String> {
    let (v, _) = lohuwika_route::check::check_board(board, None).map_err(|e| e.to_string())?;
    if v.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} violations ({:?})",
            v.len(),
            v.iter().take(3).map(|x| &x.what).collect::<Vec<_>>()
        ))
    }
}

/// `kicad-cli pcb drc` (KiCad 10) on a board: `Ok` with 0 errors and 0 unconnected items.
/// `KICAD_CLI` overrides the program.
pub fn kicad_drc(board: &Path, refill: bool) -> Result<(), String> {
    let cli = std::env::var("KICAD_CLI").unwrap_or_else(|_| "kicad-cli".to_owned());
    let report = board.with_extension("drc.json");
    let mut c = Command::new(cli);
    c.args(["pcb", "drc", "--format", "json", "--severity-all", "-o"])
        .arg(&report);
    if refill {
        c.arg("--refill-zones");
    }
    let st = c
        .arg(board)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("kicad-cli not found ({e}): install KiCad 10 or set KICAD_CLI"))?;
    let text = fs::read_to_string(&report).map_err(|e| {
        format!(
            "no DRC report ({e}); kicad-cli said {}",
            String::from_utf8_lossy(&st.stderr)
        )
    })?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let errors: Vec<String> = v["violations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["severity"] == "error")
        .map(|x| x["type"].as_str().unwrap_or("").to_owned())
        .collect();
    let unconnected = v["unconnected_items"].as_array().map_or(0, Vec::len);
    if errors.is_empty() && unconnected == 0 {
        Ok(())
    } else {
        Err(format!(
            "{} errors {:?}, {unconnected} unconnected",
            errors.len(),
            errors.iter().take(5).collect::<Vec<_>>()
        ))
    }
}

/// Segments of a board file: (layer, width, net).
pub fn segments(board: &Path) -> Vec<(String, f64, String)> {
    let text = fs::read_to_string(board).expect("read board");
    let root = lohuwika_layout::sexpr::parse(&text).expect("parse board");
    root.children("segment")
        .map(|s| {
            (
                s.child("layer")
                    .and_then(|l| l.str_arg(0))
                    .unwrap_or("")
                    .to_owned(),
                s.child("width").and_then(|w| w.num(0)).unwrap_or(0.0),
                s.child("net")
                    .and_then(|n| n.str_arg(0))
                    .unwrap_or("")
                    .to_owned(),
            )
        })
        .collect()
}
