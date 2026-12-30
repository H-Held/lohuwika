# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""`.options reduce=0` against `reduce=1` (LoHuWiKa#358).

    python scripts/bench/reduce/bench.py <lohuwika> [--runs 7] [--more <netlist> ...]

Both options in turn, one process per run. Time: `compute_s` of `--timing` (netlist in memory to
last value) and `solve_s` + `plan_s`, medians. Also the largest difference of the results, as a
part of the largest value of its column; rows are compared when both runs have the same number.
"""

import argparse
import csv
import json
import pathlib
import statistics
import subprocess
import tempfile

SOURCE = "V1 in 0 PULSE(0 5 10u 1u 1u 200u 500u)\n"
END = ".tran 1u 1m\n"


def generated():
    """The two circuits the pass is made for."""
    series = "".join(f"R{k} n{k} n{k + 1} 10\n" for k in range(100))
    series = series.replace(" n0 ", " in ").replace(" n100 ", " out ")
    parallel = "".join(f"C{k} out 0 100p\n" for k in range(100))
    return {
        "series_100r": f"* series\n{SOURCE}{series}C1 out 0 10n\n{END}",
        "parallel_100c": f"* parallel\n{SOURCE}R1 in out 1k\n{parallel}{END}",
    }


def with_option(text, value):
    """The option line behind the title."""
    title, rest = text.split("\n", 1)
    return f"{title}\n.options reduce={value}\n{rest}"


def run(program, netlist, output):
    """Timing line and notice of one run."""
    done = subprocess.run(
        [program, "run", str(netlist), "--timing", "-o", str(output)],
        capture_output=True, text=True, check=False,
    )
    lines = done.stderr.splitlines()
    timing = [json.loads(t) for t in lines if t.startswith("{")]
    if not timing:
        raise SystemExit(f"{netlist}: {done.stderr}")
    notice = [t for t in lines if "reduce: " in t]
    return timing[0], notice[0].split("reduce: ")[1] if notice else ""


def difference(a, b):
    """Largest difference of two result files relative to the peak of its column."""
    with open(a, encoding="utf-8") as fa, open(b, encoding="utf-8") as fb:
        x, y = list(csv.reader(fa)), list(csv.reader(fb))
    if x[0] != y[0] or len(x) != len(y):
        return f"rows {len(x) - 1} / {len(y) - 1}"
    worst = 0.0
    for ca, cb in zip(zip(*x[1:]), zip(*y[1:])):
        va, vb = [float(v) for v in ca], [float(v) for v in cb]
        peak = max(map(abs, va))
        if peak > 0:
            worst = max(worst, max(abs(p - q) for p, q in zip(va, vb)) / peak)
    return f"{worst:.1e}"


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    p.add_argument("program")
    p.add_argument("--runs", type=int, default=7)
    p.add_argument("--more", nargs="*", default=[])
    a = p.parse_args()
    circuits = generated()
    for f in a.more:
        path = pathlib.Path(f)
        name = path.stem if path.stem != "circuit" else path.parent.name
        circuits[name] = path.read_text(encoding="utf-8")
    print("| Circuit | Merged | Unknowns 0 / 1 | plan + solve ms 0 / 1 | compute ms 0 / 1 "
          "| Difference |")
    print("|---|---|---|---|---|---|")
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        for name, text in circuits.items():
            files = [folder / f"{name}{v}.cir" for v in (0, 1)]
            outs = [folder / f"{name}{v}.csv" for v in (0, 1)]
            for v in (0, 1):
                files[v].write_text(with_option(text, v), encoding="utf-8")
            times = [[], []]
            for _ in range(a.runs):
                for v in (0, 1):
                    times[v].append(run(a.program, files[v], outs[v]))
            solve = [statistics.median((t["plan_s"] + t["solve_s"]) * 1e3 for t, _ in r)
                     for r in times]
            total = [statistics.median(t["compute_s"] * 1e3 for t, _ in r) for r in times]
            unknowns = [r[0][0]["unknowns"] for r in times]
            print(f"| `{name}` | {times[1][0][1]} | {unknowns[0]} / {unknowns[1]} "
                  f"| {solve[0]:.2f} / {solve[1]:.2f} | {total[0]:.2f} / {total[1]:.2f} "
                  f"| {difference(*outs)} |", flush=True)


if __name__ == "__main__":
    main()
