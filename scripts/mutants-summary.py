#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Sum up cargo-mutants reports as Markdown (LoHuWiKa#210).

Usage: python scripts/mutants-summary.py <outcomes.json>...

Adds the shards of a crate. Prints the table of docs/MUTATION_BASELINE.md (one
row per crate) and the missed mutants per crate. Score = caught and timeout /
(caught, timeout and missed). A mutant that is in two files counts once; the
last file wins. Exit 2 if a file cannot be read.
"""

import json
import sys

KEYS = {
    "CaughtMutant": "caught",
    "MissedMutant": "missed",
    "Unviable": "unviable",
    "Timeout": "timeout",
}


def read(path):
    """(crate, name, summary) of every mutant in one outcomes.json."""
    with open(path, encoding="utf-8") as f:
        data = json.load(f)
    for o in data["outcomes"]:
        if isinstance(o["scenario"], dict):
            m = o["scenario"]["Mutant"]
            yield m["package"], m["name"], KEYS[o["summary"]]


def main(argv):
    if len(argv) < 2:
        print("usage: mutants-summary.py <outcomes.json>...", file=sys.stderr)
        return 2
    crates = {}
    for path in argv[1:]:
        try:
            for crate, name, result in read(path):
                crates.setdefault(crate, {})[name] = result
        except (OSError, ValueError, KeyError, TypeError):
            print(f"mutants-summary: cannot read {path}", file=sys.stderr)
            return 2
    print("| Crate | Tested | Caught | Missed | Unviable | Timeout | Score |")
    print("|---|---|---|---|---|---|---|")
    for crate in sorted(crates):
        r = list(crates[crate].values())
        n = {k: r.count(k) for k in KEYS.values()}
        found = n["caught"] + n["timeout"]
        viable = found + n["missed"]
        score = f"{100 * found / viable:.0f} %" if viable else "-"
        print(
            f"| `{crate}` | {len(r)} | {n['caught']} | {n['missed']} "
            f"| {n['unviable']} | {n['timeout']} | {score} |"
        )
    for crate in sorted(crates):
        missed = sorted(k for k, v in crates[crate].items() if v == "missed")
        if missed:
            print(f"\n### `{crate}`\n")
            for name in missed:
                print(f"- `{name}`")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
