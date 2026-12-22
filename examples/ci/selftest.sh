#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
#
# Self-test of the action script (LoHuWiKa#056) without GitHub: binary input, download
# from a file:// release copy with SHA256SUMS, wrong checksum, missing release, empty
# glob, same report name twice, empty input. Usage: examples/ci/selftest.sh <path to
# lohuwika>. Prints "selftest ok" at the end.
set -euo pipefail
bin="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
root="$(cd "$(dirname "$0")/../.." && pwd)"
script="$root/scripts/ci-action.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
cd "$root"

check() { # check <name> <expected exit> <expected stderr part> -- env...
  local name="$1" want="$2" text="$3"
  shift 4
  local code=0
  env "$@" GITHUB_OUTPUT="$tmp/$name.out" bash "$script" >"$tmp/$name.log" 2>&1 || code=$?
  if [ "$code" -ne "$want" ] || ! grep -qF -- "$text" "$tmp/$name.log"; then
    echo "selftest $name: exit $code (want $want), log:" >&2
    cat "$tmp/$name.log" >&2
    exit 1
  fi
}

# C1: binary input, passing netlists.
check c1 0 "1 netlists, 0 failed" -- LOHUWIKA_BINARY="$bin" \
  LOHUWIKA_NETLISTS="examples/ci/pass/*.cir" LOHUWIKA_REPORT_DIR="$tmp/r1"
grep -qx "failed=0" "$tmp/c1.out"
test -s "$tmp/r1/rc.xml" && test -s "$tmp/r1/rc.json"

# C2: pass and fail: step fails, failed=1, reports for both.
check c2 1 "2 netlists, 1 failed" -- LOHUWIKA_BINARY="$bin" \
  LOHUWIKA_NETLISTS="examples/ci/**/*.cir" LOHUWIKA_REPORT_DIR="$tmp/r2"
grep -qx "failed=1" "$tmp/c2.out"
for n in rc rc_slow; do test -s "$tmp/r2/$n.xml" && test -s "$tmp/r2/$n.json"; done

# C3: download from a release copy with the GitHub layout.
rel="$tmp/rel/v9.9.9"
mkdir -p "$rel" "$tmp/pkg/lohuwika-9.9.9-x86_64-unknown-linux-gnu" "$tmp/rel/latest"
cp "$bin" "$tmp/pkg/lohuwika-9.9.9-x86_64-unknown-linux-gnu/lohuwika"
asset="lohuwika-9.9.9-x86_64-unknown-linux-gnu.tar.gz"
tar -czf "$rel/$asset" -C "$tmp/pkg" .
(cd "$rel" && sha256sum "$asset" >SHA256SUMS)
echo "9.9.9" >"$tmp/rel/latest/VERSION"
check c3 0 "1 netlists, 0 failed" -- LOHUWIKA_RELEASE_URL="file://$tmp/rel" \
  LOHUWIKA_VERSION=9.9.9 LOHUWIKA_NETLISTS="examples/ci/pass/*.cir" LOHUWIKA_REPORT_DIR="$tmp/r3"
check c3-latest 0 "1 netlists, 0 failed" -- LOHUWIKA_RELEASE_URL="file://$tmp/rel" \
  LOHUWIKA_VERSION=latest LOHUWIKA_NETLISTS="examples/ci/pass/*.cir" LOHUWIKA_REPORT_DIR="$tmp/r3b"

# C4: wrong checksum: fails, lohuwika not executed (no report directory).
cp -r "$tmp/rel" "$tmp/bad"
echo "0000000000000000000000000000000000000000000000000000000000000000  $asset" \
  >"$tmp/bad/v9.9.9/SHA256SUMS"
check c4 1 "lohuwika-action: checksum mismatch for $asset" -- LOHUWIKA_RELEASE_URL="file://$tmp/bad" \
  LOHUWIKA_VERSION=9.9.9 LOHUWIKA_NETLISTS="examples/ci/pass/*.cir" LOHUWIKA_REPORT_DIR="$tmp/r4"
test ! -e "$tmp/r4"

# Missing release.
check missing 1 "lohuwika-action: release 1.2.3 not found" -- LOHUWIKA_RELEASE_URL="file://$tmp/rel" \
  LOHUWIKA_VERSION=1.2.3 LOHUWIKA_NETLISTS="examples/ci/pass/*.cir" LOHUWIKA_REPORT_DIR="$tmp/r5"

# C5: glob without match.
check c5 1 "lohuwika-action: no netlist matches 'nothing/*.cir'" -- LOHUWIKA_BINARY="$bin" \
  LOHUWIKA_NETLISTS="nothing/*.cir" LOHUWIKA_REPORT_DIR="$tmp/r6"

# Two netlists with the same report name: fails before running.
mkdir -p "$tmp/d1" "$tmp/d2"
cp examples/ci/pass/rc.cir "$tmp/d1/" && cp examples/ci/pass/rc.cir "$tmp/d2/"
check same-name 1 "lohuwika-action: two netlists named 'rc'" -- LOHUWIKA_BINARY="$bin" \
  LOHUWIKA_NETLISTS="$tmp/d1/*.cir $tmp/d2/*.cir" LOHUWIKA_REPORT_DIR="$tmp/r7"
test ! -e "$tmp/r7"

# Report names (LoHuWiKa#093): the extension is cut from the file name, not from the path.
mkdir -p "$tmp/n/a.b" "$tmp/n/x"
for n in a.b/net a.b/other x/rc.v2.cir x/.cir; do cp examples/ci/pass/rc.cir "$tmp/n/$n"; done
check names 0 "4 netlists, 0 failed" -- LOHUWIKA_BINARY="$bin" \
  LOHUWIKA_NETLISTS="$tmp/n/a.b/net $tmp/n/a.b/other $tmp/n/x/rc.v2.cir $tmp/n/x/.cir" \
  LOHUWIKA_REPORT_DIR="$tmp/r11"
for n in net other rc.v2 .cir; do
  for e in csv xml json; do test -s "$tmp/r11/$n.$e" || { echo "selftest names: no $n.$e" >&2; exit 1; }; done
done

# Input netlists empty.
check no-input 1 "lohuwika-action: input netlists is required" -- LOHUWIKA_BINARY="$bin" \
  LOHUWIKA_NETLISTS= LOHUWIKA_REPORT_DIR="$tmp/r8"

# C6: variables of the former tool name are a fallback (the new name wins).
check old-env 0 "1 netlists, 0 failed" -- MSPICE_BINARY="$bin" MSPICE_NETLISTS="examples/ci/pass/*.cir" MSPICE_REPORT_DIR="$tmp/r9" # alter-name-fallback
test -s "$tmp/r9/rc.xml"
check old-env-new-wins 0 "1 netlists, 0 failed" -- LOHUWIKA_BINARY="$bin" LOHUWIKA_NETLISTS="examples/ci/pass/*.cir" LOHUWIKA_REPORT_DIR="$tmp/r10" MSPICE_NETLISTS="nothing/*.cir" # alter-name-fallback
test -s "$tmp/r10/rc.xml"

echo "selftest ok"
