// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika-mcp`: one local process that connects KiCad (IPC API), LoHuWiKa and AI
//! clients over MCP (LoHuWiKa#021). Later tickets add tools with [`server::Server::add_tool`]
//! and control commands with [`control::Commands::add`]. Spec: `docs/api/mcp.md`.

pub mod checks;
pub mod cli;
pub mod control;
pub mod deadline;
pub mod error;
pub mod http;
pub mod kicad;
pub mod kicad_cli;
pub mod layout;
pub mod lohuwika;
pub mod nng;
pub mod proto;
pub mod server;
#[cfg(all(test, unix))]
mod test_support;
pub mod token;
pub mod tools;
