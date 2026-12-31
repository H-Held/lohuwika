// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika layout decoupling <board> --reference --apply` (LoHuWiKa#102): moves the capacitors in the
//! KiCad that has the board open. Format: `docs/api/layout.md`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use lohuwika_layout::apply::{self, Plan};
use lohuwika_layout::{LayoutError, Options};
use lohuwika_mcp::kicad::KicadClient;
use lohuwika_mcp::live_board::LiveBoard;
use lohuwika_trace::time;

fn no_kicad(why: impl std::fmt::Display, board: &Path) -> LayoutError {
    let text = format!("--apply needs '{}' open in KiCad: {why}", board.display());
    LayoutError::input("E1327", text)
}

/// Move the capacitors, or with `dry_run` only say which would move. On an error the board file is
/// unchanged, except for E1328, whose text says what to do.
pub(crate) fn apply(opts: &Options, dry_run: bool) -> Result<Plan, LayoutError> {
    let (mut plan, bytes) = apply::plan(opts)?;
    plan.dry_run = dry_run;
    if dry_run || plan.moves.is_empty() {
        return Ok(plan);
    }
    let file = &opts.board;
    let live = LiveBoard::open(KicadClient::from_env(None), file).map_err(|e| no_kicad(e, file))?;
    if live.content().map_err(|e| no_kicad(e, file))? != bytes {
        let text = "board has unsaved changes in KiCad; save or close it first";
        return Err(LayoutError::input("E1325", text.to_owned()));
    }
    let backup = back_up(file, &bytes)?;
    let copy = backup.display();
    for (k, m) in plan.moves.iter().enumerate() {
        live.move_footprint(&m.uuid, m.to.0, m.to.1).map_err(|e| {
            let undo = match k {
                0 => "nothing was moved".to_owned(),
                _ => format!("{k} moved in KiCad, not saved: undo them there with Ctrl+Z"),
            };
            let text = format!("cannot move {}: {e}; {undo}", m.reference);
            LayoutError::input("E1328", text)
        })?;
    }
    live.save().map_err(|e| {
        let text = format!(
            "KiCad did not save the board: {e}; the capacitors are moved there, the board before is in \
             '{copy}'"
        );
        LayoutError::input("E1328", text)
    })?;
    Ok(plan)
}

/// `<board>.bak-YYYYMMDD-HHMMSS` (UTC) with the bytes of the board. Never replaces a file.
fn back_up(board: &Path, bytes: &[u8]) -> Result<PathBuf, LayoutError> {
    let now = time::format_utc_ms(time::now_ms());
    // `2026-12-31T04:20:00.123Z`
    let digits: String = now.chars().filter(char::is_ascii_digit).take(14).collect();
    let (day, clock) = digits.split_at(8);
    let mut name = board.as_os_str().to_owned();
    name.push(format!(".bak-{day}-{clock}"));
    let path = PathBuf::from(name);
    let write = || {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let done = f.write_all(bytes).and_then(|()| f.sync_all());
        if done.is_err() {
            drop(f);
            let _ = fs::remove_file(&path);
        }
        done
    };
    write().map_err(|e| {
        let text = format!("cannot write backup '{}': {e}", path.display());
        LayoutError::input("E1326", text)
    })?;
    Ok(path)
}
