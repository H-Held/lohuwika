#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
#
# Body of the GitHub Action (action.yml, LoHuWiKa#056). Inputs by environment:
#   LOHUWIKA_VERSION     release to download (default latest)
#   LOHUWIKA_NETLISTS    glob(s) of netlists, required
#   LOHUWIKA_REPORT_DIR  report directory (default lohuwika-reports)
#   LOHUWIKA_BINARY      lohuwika binary; set: no download
#   LOHUWIKA_RELEASE_URL base of the release downloads (default GitHub Releases of
#                      H-Held/lohuwika; tests use a file:// copy with the same layout)
#   GH_TOKEN           optional, for the GitHub API (version latest)
# Writes failed=<n> to $GITHUB_OUTPUT when set. Exit 1 when a netlist failed.
set -euo pipefail

say() { echo "lohuwika-action: $*" >&2; }
fail() { say "$*"; exit 1; }
# Report file name of a netlist: file name without its last extension. A name that only starts
# with a dot (`.cir`) stays whole.
report_name() {
  local file="${1##*/}"
  local name="${file%.*}"
  echo "${name:-$file}"
}

# Variables of the former tool name still work; the new name wins when both are set.
for v in VERSION NETLISTS REPORT_DIR BINARY RELEASE_URL; do
  old="MSPICE_$v" # alter-name-fallback
  new="LOHUWIKA_$v"
  if [ -z "${!new+x}" ] && [ -n "${!old:-}" ]; then export "$new=${!old}"; fi
done

repo_url="https://github.com/H-Held/lohuwika"
version="${LOHUWIKA_VERSION:-latest}"
report_dir="${LOHUWIKA_REPORT_DIR:-lohuwika-reports}"
binary="${LOHUWIKA_BINARY:-}"
globs="${LOHUWIKA_NETLISTS:-}"
[ -n "$globs" ] || fail "input netlists is required"

# Netlists first: a wrong glob fails before any download.
shopt -s globstar nullglob
netlists=()
for g in $globs; do
  netlists+=($g)
done
shopt -u nullglob
[ "${#netlists[@]}" -gt 0 ] || fail "no netlist matches '$globs'"
declare -A seen=()
for n in "${netlists[@]}"; do
  name="$(report_name "$n")"
  if [ -n "${seen[$name]:-}" ]; then
    fail "two netlists named '$name' ($n, ${seen[$name]}); reports would overwrite each other"
  fi
  seen[$name]="$n"
done

if [ -z "$binary" ]; then
  if [ "$(uname -s)" != "Linux" ] || [ "$(uname -m)" != "x86_64" ]; then
    fail "only Linux x86_64 runners are supported"
  fi
  base="${LOHUWIKA_RELEASE_URL:-$repo_url/releases/download}"
  if [ "$version" = "latest" ]; then
    if [ -n "${LOHUWIKA_RELEASE_URL:-}" ]; then
      version="$(curl -fsSL "$base/latest/VERSION" 2>/dev/null)" ||
        fail "release latest not found"
    else
      auth=()
      [ -n "${GH_TOKEN:-}" ] && auth=(-H "Authorization: Bearer $GH_TOKEN")
      version="$(curl -fsSL "${auth[@]}" https://api.github.com/repos/H-Held/lohuwika/releases/latest |
        sed -n 's/.*"tag_name": *"v\{0,1\}\([^"]*\)".*/\1/p' | head -n 1)" || true
      [ -n "$version" ] || fail "release latest not found"
    fi
  fi
  version="${version#v}"
  asset="lohuwika-$version-x86_64-unknown-linux-gnu.tar.gz"
  work="$(mktemp -d)"
  trap 'rm -rf "$work"' EXIT
  curl -fsSL -o "$work/$asset" "$base/v$version/$asset" ||
    fail "release $version not found"
  curl -fsSL -o "$work/SHA256SUMS" "$base/v$version/SHA256SUMS" ||
    fail "release $version not found"
  want="$(awk -v a="$asset" '$2 == a || $2 == "*" a { print $1 }' "$work/SHA256SUMS")"
  have="$(sha256sum "$work/$asset" | cut -d' ' -f1)"
  if [ -z "$want" ] || [ "$want" != "$have" ]; then
    fail "checksum mismatch for $asset"
  fi
  mkdir "$work/x"
  tar -xzf "$work/$asset" -C "$work/x"
  binary="$(find "$work/x" -type f -name lohuwika | head -n 1)"
  [ -n "$binary" ] || fail "no lohuwika binary in $asset"
  chmod +x "$binary"
fi
[ -x "$binary" ] || fail "binary '$binary' is not an executable file"

mkdir -p "$report_dir"
"$binary" --version >&2
failed=0
for n in "${netlists[@]}"; do
  name="$(report_name "$n")"
  code=0
  "$binary" run "$n" -o "$report_dir/$name.csv" \
    --report junit "$report_dir/$name.xml" \
    --report json "$report_dir/$name.json" || code=$?
  if [ "$code" -ne 0 ]; then
    failed=$((failed + 1))
    say "$n: exit code $code"
  fi
done
if [ -n "${GITHUB_OUTPUT:-}" ]; then
  echo "failed=$failed" >>"$GITHUB_OUTPUT"
fi
echo "lohuwika-action: ${#netlists[@]} netlists, $failed failed" >&2
[ "$failed" -eq 0 ] || exit 1
