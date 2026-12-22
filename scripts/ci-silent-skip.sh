#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
#
# CI check for silent skips (LoHuWiKa#215 R3). Reads the output of
# `cargo test ... -- --show-output` (file arguments or standard input). Each
# `skipped: folder writable (root?)` line (LoHuWiKa#121, TC-121-1, TC-121-2) is a
# failure in CI: prints `silent skip in CI: <test>` and exits 1. The test name
# comes from the `---- <test> stdout ----` header above the line. Local root
# runs keep the skip; only CI calls this script.
#
# Usage: scripts/ci-silent-skip.sh [test output file ...]
set -euo pipefail

awk '
  /^---- .* stdout ----$/ { test = $0; sub(/^---- /, "", test); sub(/ stdout ----$/, "", test); next }
  $0 == "skipped: folder writable (root?)" {
    print "silent skip in CI: " (test == "" ? "unknown test" : test)
    found = 1
  }
  END { exit found }
' "$@"
