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
pub mod deadline;
pub mod error;
pub mod footprint;
pub mod http;
pub mod kicad;
pub mod kicad_cli;
pub mod layout;
pub mod lohuwika;
pub mod msg;
pub mod nng;
pub mod pcb_edit;
pub mod proto;
pub mod server;
pub mod token;
pub mod tools;

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod test_script {
    use std::path::Path;

    /// Write an executable script from a child process (TC-022-2). A write descriptor of this
    /// process would be inherited by a child that another test thread forks at that moment, and
    /// starting the script would then fail with ETXTBSY ("Text file busy", execve(2)).
    pub(crate) fn write(path: &Path, text: &str) {
        use std::io::Write as _;
        let mut c = std::process::Command::new("/bin/sh")
            .args(["-c", "cat > \"$0\" && chmod 755 \"$0\""])
            .arg(path)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        assert!(
            c.wait().unwrap().success(),
            "cannot write {}",
            path.display()
        );
    }
}
