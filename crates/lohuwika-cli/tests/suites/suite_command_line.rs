// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Test program: command line, options and output files. One module per file of `tests/`.

#[path = "../../../lohuwika-cosim/tests/support/fake.rs"]
mod fake;
#[path = "../support/mod.rs"]
mod support;

#[path = "../calc_cli.rs"]
mod calc_cli;
#[path = "../calc_sizing.rs"]
mod calc_sizing;
#[path = "../cli.rs"]
mod cli;
#[path = "../cli_binary.rs"]
mod cli_binary;
#[path = "../compact_results.rs"]
mod compact_results;
#[path = "../max_steps.rs"]
mod max_steps;
#[path = "../outputs.rs"]
mod outputs;
#[path = "../reuse_plan.rs"]
mod reuse_plan;
#[path = "../run_warnings.rs"]
mod run_warnings;
#[path = "../step.rs"]
mod step;
#[path = "../stream_output.rs"]
mod stream_output;
#[path = "../test_cmd.rs"]
mod test_cmd;
#[path = "../threads.rs"]
mod threads;
#[path = "../trace_cli.rs"]
mod trace_cli;
#[path = "../usage_errors.rs"]
mod usage_errors;
#[path = "../version.rs"]
mod version;
