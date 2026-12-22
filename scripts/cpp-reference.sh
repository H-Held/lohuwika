#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
#
# Builds the C++ reference binaries of commit 759ab38 for the ignored differential tests
# (LoHuWiKa#215): the C++ `lohuwika` (CLI, with the maths routing of engine-golden/gen, as for
# the golden data) and the C++ `lohuwika-libcheck`. See engine-golden/README.md.
#
# 759ab38 still uses the old project name MSpice (targets `mspice_core`, binary `mspice`,
# messages and JSON schema names with `mspice`). Commit 0e4a59d renamed the Rust side
# mechanically; this script applies the same rename to the extracted C++ sources and paths
# (mspice-kicad -> lohuwika-eda, MSpice -> LoHuWiKa, mspice -> lohuwika, MSPICE -> LOHUWIKA),
# nothing else. So engine-golden/gen/CMakeLists.txt builds against it unchanged.
#
# Usage: scripts/cpp-reference.sh <output dir>
# Result: <output dir>/bin/lohuwika and <output dir>/bin/lohuwika-libcheck.
# Needs: git with commit 759ab38 (fetched if missing), cmake, ninja, a C++20 compiler, cargo.
set -euo pipefail

REF=759ab381a12420819ce2c802605e0c0095c946d1
[ $# -eq 1 ] || { echo "usage: $0 <output dir>" >&2; exit 2; }
root=$(git rev-parse --show-toplevel)
mkdir -p "$1"
out=$(cd "$1" && pwd)

echo "C++ reference commit: $REF"
if ! git -C "$root" cat-file -e "$REF^{commit}" 2>/dev/null; then
  git -C "$root" fetch --no-tags --depth=1 origin "$REF"
fi
rm -rf "$out/src" "$out/gen" "$out/bin"
mkdir -p "$out/src" "$out/gen" "$out/bin"
git -C "$root" archive "$REF" engine library/tools/libcheck library/docs/errors | tar -x -C "$out/src"

# 1. lohuwika-math as a C ABI static library. Built from a copy: its Cargo.lock still names
#    lohuwika-math 0.1.0 (workspace version is 0.1.0-dev since LoHuWiKa#115), so `--locked`
#    fails and cargo would rewrite the protected file. lohuwika-math has no dependencies:
#    `--offline` is enough.
rm -rf "$out/mathlib"
cp -r "$root/engine-golden/gen/mathlib" "$out/mathlib"
rm -rf "$out/mathlib/target"
sed -i "s|path = \"../../../crates/lohuwika-math\"|path = \"$root/crates/lohuwika-math\"|" \
  "$out/mathlib/Cargo.toml"
grep -q "path = \"$root/crates/lohuwika-math\"" "$out/mathlib/Cargo.toml" ||
  { echo "error: engine-golden/gen/mathlib/Cargo.toml: lohuwika-math path not found" >&2; exit 1; }
CARGO_TARGET_DIR="$out/mathlib-target" cargo build --release --offline \
  --manifest-path "$out/mathlib/Cargo.toml"
lib="$out/mathlib-target/release/liblohuwika_math_capi.a"

# 2. the rename of 0e4a59d on the C++ sources, then the C++ CLI with the maths routing
rename() { sed -e 's/mspice-kicad/lohuwika-eda/g' -e 's/MSpice/LoHuWiKa/g' -e 's/mspice/lohuwika/g' \
  -e 's/MSPICE/LOHUWIKA/g'; }
find "$out/src" -depth -name '*mspice*' | while read -r p; do
  mv "$p" "$(dirname "$p")/$(basename "$p" | rename)"
done
grep -rlI -e mspice -e MSpice -e MSPICE "$out/src" | while read -r f; do
  rename < "$f" > "$f.tmp" && mv "$f.tmp" "$f"
done
if grep -rqiI mspice "$out/src"; then echo "error: rename of the C++ sources incomplete" >&2; exit 1; fi
cp -r "$root/engine-golden/gen/." "$out/gen/"
rm -rf "$out/gen/mathlib"
cmake -S "$out/gen" -B "$out/build/cli" -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DLOHUWIKA_ENGINE_DIR="$out/src/engine" -DLOHUWIKA_MATH_CAPI="$lib"
cmake --build "$out/build/cli" --target lohuwika_cli

# 3. C++ lohuwika-libcheck
cmake -S "$out/src/library/tools/libcheck" -B "$out/build/libcheck" -G Ninja \
  -DCMAKE_BUILD_TYPE=Release
cmake --build "$out/build/libcheck" --target lohuwika-libcheck

cp "$out/build/cli/engine/lohuwika" "$out/bin/lohuwika"
cp "$out/build/libcheck/lohuwika-libcheck" "$out/bin/lohuwika-libcheck"
echo "$REF" > "$out/bin/COMMIT"
echo "C++ reference binaries of $REF in $out/bin"
