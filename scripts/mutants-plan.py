#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Shards of one CI mutation run (LoHuWiKa#210), as a JSON matrix for GitHub Actions.

Usage: python scripts/mutants-plan.py --jobs J --turn T <crate>=<mutants>...

One shard holds at most SHARD_SIZE mutants. All shards of the crates form one
ring; run number T takes the next J shards of it. After ceil(shards / J) runs
in a row every mutant ran once. Prints {"include": [{"crate", "shard"}, ...]}.
Exit 2 on a usage error.
"""

import json
import re
import sys

# Measured 2026-12-22 (docs/MUTATION_BASELINE.md): 35 s per caught mutant, 85 s per
# missed one on 8 cores. Twice that on a CI runner: 150 mutants take at most
# 150 * 170 s = 7 h if all are missed, about 3.5 h with 1 in 5 missed.
SHARD_SIZE = 150


def shards(crates):
    """All (crate, "K/N") pairs, crate by crate."""
    out = []
    for crate, mutants in crates:
        n = max(1, -(-mutants // SHARD_SIZE))
        out += [(crate, f"{k}/{n}") for k in range(n)]
    return out


def plan(crates, jobs, turn):
    ring = shards(crates)
    count = min(jobs, len(ring))
    rounds = -(-len(ring) // count)
    first = turn % rounds * count
    return ring[first : first + count]


def main(argv):
    try:
        if argv[1] != "--jobs" or argv[3] != "--turn" or len(argv) < 6:
            raise ValueError
        jobs, turn = int(argv[2]), int(argv[4])
        crates = []
        for arg in argv[5:]:
            m = re.fullmatch(r"([a-z0-9-]+)=([1-9][0-9]*)", arg)
            if not m:
                raise ValueError
            crates.append((m[1], int(m[2])))
        if jobs < 1 or turn < 0:
            raise ValueError
    except (IndexError, ValueError):
        print("usage: mutants-plan.py --jobs J --turn T <crate>=<mutants>...", file=sys.stderr)
        return 2
    include = [{"crate": c, "shard": s} for c, s in plan(crates, jobs, turn)]
    print(json.dumps({"include": include}))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
