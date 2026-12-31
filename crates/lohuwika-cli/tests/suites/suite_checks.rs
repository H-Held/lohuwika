// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Test program: measurements, checks, reports and repository rules. One module per file of `tests/`.

#[path = "../support/mod.rs"]
mod support;

#[path = "../ci_action.rs"]
mod ci_action;
#[path = "../html_report.rs"]
mod html_report;
#[path = "../measure.rs"]
mod measure;
#[path = "../oracle_protection.rs"]
mod oracle_protection;
#[path = "../package.rs"]
mod package;
#[path = "../ratings.rs"]
mod ratings;
#[path = "../report.rs"]
mod report;
#[path = "../robust.rs"]
mod robust;
#[path = "../test_pairs.rs"]
mod test_pairs;
#[path = "../tolerance.rs"]
mod tolerance;
