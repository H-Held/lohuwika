// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! A board file that is open in KiCad, for `lohuwika layout decoupling --apply` (LoHuWiKa#102): the
//! program moves footprints with the same tool as an AI client (`pcb_move_item`), in the same
//! process, and lets KiCad save.

use crate::checks::{self, OpenDocument};
use crate::error::McpError;
use crate::kicad::KicadClient;
use crate::pcb_edit::{self, EditConfig};
use crate::proto::Writer;
use crate::server::{Config, Server};
use crate::tools::Levels;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

/// The board of the PCB editor.
pub struct LiveBoard {
    kicad: KicadClient,
    document: OpenDocument,
    file_name: OsString,
    server: Server,
}

impl LiveBoard {
    /// `file` in the PCB editor.
    ///
    /// # Errors
    /// No KiCad, no board, another board.
    pub fn open(kicad: KicadClient, file: &Path) -> Result<Self, McpError> {
        let (document, file_name) = checks::open_pcb(&kicad)?;
        let open = Path::new(&document.project_dir).join(&file_name);
        let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if !same(&open, file) {
            let text = format!("KiCad has '{}' open", open.display());
            return Err(McpError::no_document(text));
        }
        let mut config = Config::from_env();
        config.kicad = kicad.clone();
        config.levels = Levels::parse("read,edit").map_err(McpError::internal)?;
        let log = Arc::clone(&config.log);
        let mut server = Server::new(config);
        // The user who gave the command is the one who would confirm.
        for tool in pcb_edit::tools(EditConfig { confirm: None, log }) {
            server.add_tool(tool);
        }
        Ok(Self {
            kicad,
            document,
            file_name,
            server,
        })
    }

    /// The board as KiCad would save it now. Equal to the file: no unsaved changes.
    ///
    /// # Errors
    /// KiCad gives no copy.
    pub fn content(&self) -> Result<Vec<u8>, McpError> {
        let root = std::env::temp_dir();
        let (_folder, copy) =
            checks::save_board_copy(&self.kicad, &self.document, &self.file_name, &root)?;
        std::fs::read(&copy)
            .map_err(|e| McpError::check_failed(format!("cannot read the copy: {e}")))
    }

    /// Move the footprint `uuid` to `(x, y)` in mm with the orientation `degrees`; one undo step.
    ///
    /// # Errors
    /// The one of the tool `pcb_move_item`; the footprint stays where it is.
    pub fn move_footprint(
        &self,
        uuid: &str,
        (x, y): (f64, f64),
        degrees: f64,
    ) -> Result<(), String> {
        let answer = self.server.handle_value(json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {
                "name": "pcb_move_item",
                "arguments": {"uuid": uuid, "x_mm": x, "y_mm": y, "rotation": degrees},
            },
        }));
        let error = answer.as_ref().and_then(|a| a.get("error"));
        match error {
            None => Ok(()),
            Some(e) => {
                let text = e.get("message").and_then(Value::as_str);
                Err(text.unwrap_or("unknown error").to_owned())
            }
        }
    }

    /// Let KiCad save the board to its file.
    ///
    /// # Errors
    /// KiCad refuses.
    pub fn save(&self) -> Result<(), McpError> {
        let mut w = Writer::new();
        w.bytes(1, &self.document.raw);
        self.kicad
            .request("kiapi.common.commands.SaveDocument", &w.into_bytes())?;
        Ok(())
    }
}
