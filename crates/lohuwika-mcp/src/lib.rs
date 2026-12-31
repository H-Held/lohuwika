// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika-mcp`: one local process that connects KiCad (IPC API), LoHuWiKa and AI
//! clients over MCP (LoHuWiKa#021). Later tickets add tools with [`server::Server::add_tool`]
//! and control commands with [`control::Commands::add`]. Spec: `docs/api/mcp.md`.

pub mod activity;
pub mod board;
pub mod checks;
pub mod cli;
pub mod confirm;
pub mod control;
pub mod create_part;
pub mod deadline;
pub mod error;
pub mod footprint;
pub mod http;
pub mod kicad;
pub mod kicad_cli;
pub mod layout;
mod leftovers;
pub mod live_board;
pub mod lohuwika;
pub mod msg;
pub mod nng;
pub mod pcb_edit;
mod peer;
mod program;
pub mod proto;
pub mod render;
mod schematic;
pub mod server;
pub mod sim;
pub mod token;
pub mod tools;

/// Lock `m`; a panic of another thread does not spread.
fn lock<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Write `bytes` to the new file `path`. A file that is there stays; a half written one goes.
fn write_new(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    let done = std::io::Write::write_all(&mut f, bytes).and_then(|()| f.sync_all());
    drop(f);
    if done.is_err() {
        let _ = std::fs::remove_file(path);
    }
    done
}

/// Write `bytes` next to `path`, then rename over it: the file is either old or new. A link stays a
/// link: the file it names is replaced (LoHuWiKa#380).
fn write_replace(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let target = path.canonicalize();
    let path = target.as_deref().unwrap_or(path);
    let mut r = [0u8; 8];
    getrandom::fill(&mut r).map_err(|e| std::io::Error::other(e.to_string()))?;
    let hex: String = r.iter().map(|x| format!("{x:02x}")).collect();
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.lohuwika-mcp-{hex}"));
    write_new(&tmp, bytes)?;
    let replace = || -> std::io::Result<()> {
        if let Ok(m) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, m.permissions())?;
        }
        std::fs::rename(&tmp, path)
    };
    replace().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Shared with the tests in `tests/`.
#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
#[path = "../tests/common/script.rs"]
mod test_script;
