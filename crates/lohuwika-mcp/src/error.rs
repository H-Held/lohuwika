// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! MCP errors: stable JSON-RPC code, stable name, exact text (`docs/api/mcp.md`).

use crate::kicad::KicadError;
use std::fmt;

/// One MCP error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpError {
    /// JSON-RPC error code.
    pub code: i64,
    /// Stable name, also `data.error` of the answer and `error_code` of the trace.
    pub name: &'static str,
    /// Exact text.
    pub message: String,
}

impl fmt::Display for McpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for McpError {}

macro_rules! kinds {
    ($($(#[$m:meta])* $fn:ident = $code:expr, $name:expr;)*) => {
        /// Codes and names of all errors, for the documentation test.
        pub const ALL: &[(i64, &str)] = &[$(($code, $name)),*];
        impl McpError {
            $(
                $(#[$m])*
                pub fn $fn(message: impl Into<String>) -> Self {
                    Self { code: $code, name: $name, message: message.into() }
                }
            )*
        }
    };
}

kinds! {
    /// Body is not JSON.
    parse_error = -32700, "parse_error";
    /// Not a JSON-RPC 2.0 request.
    invalid_request = -32600, "invalid_request";
    /// Unknown method.
    method_not_found = -32601, "method_not_found";
    /// Unknown tool or invalid arguments; the text names the argument.
    invalid_params = -32602, "invalid_params";
    /// Tool above the permission levels of the session.
    permission_denied = -32001, "permission_denied";
    /// KiCad or LoHuWiKa is not there.
    component_unavailable = -32002, "component_unavailable";
    /// KiCad or LoHuWiKa has an incompatible version.
    component_incompatible = -32003, "component_incompatible";
    /// KiCad closed the connection during the request.
    kicad_closed = -32004, "kicad_closed";
    /// KiCad did not answer in time.
    kicad_timeout = -32005, "kicad_timeout";
    /// KiCad refused the request; KiCad's text unchanged.
    kicad_error = -32006, "kicad_error";
    /// LoHuWiKa failed.
    lohuwika_error = -32007, "lohuwika_error";
    /// No board or schematic open in KiCad (LoHuWiKa#024).
    no_document = -32008, "no_document";
    /// `kicad-cli` failed, or its report cannot be read (LoHuWiKa#024).
    check_failed = -32009, "check_failed";
    /// `kicad-cli` did not finish within the time limit; it was killed (LoHuWiKa#024).
    check_timeout = -32010, "check_timeout";
    /// An edit was refused before any write request (LoHuWiKa#022): locked item, unknown
    /// item, net, footprint or reference; nothing was sent to KiCad.
    edit_refused = -32011, "edit_refused";
    /// The owner did not confirm an edit in time (LoHuWiKa#022); nothing was changed.
    edit_not_confirmed = -32012, "edit_not_confirmed";
    /// `lohuwika layout` refused the input; code and text of the CLI (LoHuWiKa#042).
    layout_error = -32030, "layout_error";
    /// `create_part` refused the part; nothing was written (LoHuWiKa#114).
    part_refused = -32040, "part_refused";
    /// Activity sharing or the activity log is off (LoHuWiKa#026).
    activity_off = -32020, "activity_off";
    /// Bug in lohuwika-mcp.
    internal = -32603, "internal_error";
}

/// An unreadable message from KiCad (LoHuWiKa#022).
impl From<crate::proto::ProtoError> for McpError {
    fn from(e: crate::proto::ProtoError) -> Self {
        Self::kicad_error(format!("unexpected answer from KiCad: {e}"))
    }
}

impl From<KicadError> for McpError {
    fn from(e: KicadError) -> Self {
        let text = e.to_string();
        match e {
            KicadError::NotRunning => Self::component_unavailable(text),
            KicadError::Closed => Self::kicad_closed(text),
            KicadError::Timeout(_) => Self::kicad_timeout(text),
            KicadError::Status { .. } | KicadError::Protocol(_) => Self::kicad_error(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Codes and texts of `docs/api/mcp.md`: a timeout is not the closed connection next to it.
    #[test]
    fn a_kicad_timeout_has_its_own_code() {
        for (from, code, name, text) in [
            (
                KicadError::Closed,
                -32004,
                "kicad_closed",
                "KiCad closed during the request",
            ),
            (
                KicadError::Timeout(30),
                -32005,
                "kicad_timeout",
                "KiCad did not answer within 30 s",
            ),
        ] {
            let e = McpError::from(from);
            assert_eq!((e.code, e.name, e.message.as_str()), (code, name, text));
        }
    }
}
