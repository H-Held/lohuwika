#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Compare the caught mutants of two cargo-mutants runs (LoHuWiKa#210).

Usage: python scripts/mutants-compare.py A B

A and B are `outcomes.json` files of cargo-mutants, for example from
`scripts/mutants.sh` before and after a test change on the same source. A
mutant is the same in both when its name (file:line:column: mutation) is the
same. Prints three counts with their lists: caught only by A, caught only by
B, caught by both. Exit 0. Exit 2 if a file is missing or not an
`outcomes.json`.
"""

import json
import sys


def caught(path):
    """Names of the caught mutants in one outcomes.json, or None if unreadable."""
    try:
        with open(path, encoding="utf-8") as f:
            data = json.load(f)
        names = set()
        for outcome in data["outcomes"]:
            scenario = outcome["scenario"]
            if isinstance(scenario, dict) and outcome["summary"] == "CaughtMutant":
                names.add(scenario["Mutant"]["name"])
        return names
    except (OSError, ValueError, KeyError, TypeError):
        return None


def section(title, names):
    print(f"{title}: {len(names)}")
    for name in sorted(names):
        print(f"  {name}")


def main(argv):
    if len(argv) != 3:
        print("usage: mutants-compare.py A B", file=sys.stderr)
        return 2
    sets = []
    for path in argv[1:]:
        names = caught(path)
        if names is None:
            print(f"mutants-compare: cannot read {path}", file=sys.stderr)
            return 2
        sets.append(names)
    a, b = sets
    section("only A", a - b)
    section("only B", b - a)
    section("both", a & b)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
