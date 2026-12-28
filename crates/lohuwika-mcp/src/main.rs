// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Binary `lohuwika-mcp`.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(lohuwika_mcp::cli::main(&args));
}
