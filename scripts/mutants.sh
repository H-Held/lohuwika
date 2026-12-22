#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
#
# Mutation tests with cargo-mutants (LoHuWiKa#210). See docs/TESTING.md,
# section "Mutation tests".
#
# Usage: scripts/mutants.sh [--shard K/N] [--jobs J] <crate>... [-- <test args>]
#
# Per crate: mutants only in that crate, tests of the whole workspace for every
# mutant, release profile. Report in target/mutants/<crate>/ (with --shard:
# target/mutants/<crate>-shard-K-of-N/). Prints one line per crate:
#   mutants: <crate>: caught N, missed N, unviable N, timeout N
# <test args> go to the test binaries. Default: --skip speed_medium --skip speed_slow.
#
# Exit 0: all crates ran (missed mutants are no error). Exit 1: baseline tests
# fail, or cargo-mutants failed. Exit 2: usage, unknown crate, wrong tool version.
set -u

CARGO_MUTANTS_VERSION="27.1.0"

shard=""
jobs="1"
crates=()
test_args=()
have_test_args=0
while [ $# -gt 0 ]; do
    case "$1" in
        --shard) shard="${2:-}"; shift 2 || { echo "mutants: --shard needs K/N" >&2; exit 2; } ;;
        --jobs) jobs="${2:-}"; shift 2 || { echo "mutants: --jobs needs a number" >&2; exit 2; } ;;
        --) shift; test_args=("$@"); have_test_args=1; break ;;
        -*) echo "mutants: unknown option $1" >&2; exit 2 ;;
        *) crates+=("$1"); shift ;;
    esac
done
if [ ${#crates[@]} -eq 0 ]; then
    echo "usage: scripts/mutants.sh [--shard K/N] [--jobs J] <crate>... [-- <test args>]" >&2
    exit 2
fi
if [ -n "$shard" ] && ! [[ "$shard" =~ ^[0-9]+/[1-9][0-9]*$ ]]; then
    echo "mutants: --shard needs K/N, got $shard" >&2
    exit 2
fi
if ! [[ "$jobs" =~ ^[1-9][0-9]*$ ]]; then
    echo "mutants: --jobs needs a number, got $jobs" >&2
    exit 2
fi
if [ $have_test_args -eq 0 ]; then
    test_args=(--skip speed_medium --skip speed_slow)
fi

cd "$(dirname "$0")/.." || exit 2

found="$(cargo mutants --version 2>/dev/null)"
if [ "$found" != "cargo-mutants $CARGO_MUTANTS_VERSION" ]; then
    echo "mutants: need cargo-mutants $CARGO_MUTANTS_VERSION, found ${found:-none}" >&2
    echo "mutants: install: cargo install --locked cargo-mutants --version $CARGO_MUTANTS_VERSION" >&2
    exit 2
fi

members="$(cargo metadata --no-deps --format-version 1 --locked |
    python3 -c 'import json,sys; [print(p["name"]) for p in json.load(sys.stdin)["packages"]]')" || exit 2
for crate in "${crates[@]}"; do
    if ! grep -qx -- "$crate" <<<"$members"; then
        echo "mutants: unknown crate $crate" >&2
        exit 2
    fi
done

# Release profile, but no fat LTO, many codegen units and incremental builds:
# every mutant rebuilds the workspace. Same opt-level, same floating-point code.
export CARGO_PROFILE_RELEASE_LTO=false
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
export CARGO_PROFILE_RELEASE_INCREMENTAL=true
export CARGO_PROFILE_RELEASE_DEBUG=0

# Build copies need several GB: not in /tmp (often a small RAM disk).
export TMPDIR="$PWD/target/mutants/.tmp"
mkdir -p "$TMPDIR"

status=0
for crate in "${crates[@]}"; do
    name="$crate"
    shard_args=()
    label=""
    if [ -n "$shard" ]; then
        name="$crate-shard-${shard%/*}-of-${shard#*/}"
        shard_args=(--shard "$shard")
        label=" (shard $shard)"
    fi
    work="target/mutants/.work/$name"
    rm -rf "$work"
    mkdir -p "$work"
    cargo mutants --package "$crate" --test-workspace true --profile release \
        --jobs "$jobs" "${shard_args[@]}" --output "$work" \
        -- "${test_args[@]}"
    code=$?
    out="$work/mutants.out"
    # cargo-mutants exit codes: 0 all caught, 2 missed, 3 timeout, 4 baseline failed.
    case $code in
        0 | 2 | 3) ;;
        4)
            echo "mutants: baseline tests fail for $crate" >&2
            rm -rf "$work"
            status=1
            continue
            ;;
        *)
            echo "mutants: cargo-mutants failed for $crate (exit $code)" >&2
            rm -rf "$work"
            status=1
            continue
            ;;
    esac
    rm -rf "target/mutants/$name"
    mv "$out" "target/mutants/$name"
    rm -rf "$work"
    python3 - "target/mutants/$name/outcomes.json" "$crate" "$label" <<'EOF' || status=1
import json, sys
path, crate, label = sys.argv[1:]
d = json.load(open(path, encoding="utf-8"))
print(f"mutants: {crate}: caught {d['caught']}, missed {d['missed']}, "
      f"unviable {d['unviable']}, timeout {d['timeout']}{label}")
EOF
done
exit $status
