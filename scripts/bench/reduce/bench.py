# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""`.options reduce=0` against `reduce=1` (LoHuWiKa#358).

    python scripts/bench/reduce/bench.py <lohuwika> [--runs 7] [--more <netlist> ...]

Both options in turn, one process per run. Time: `compute_s` of `--timing` (netlist in memory to
last value) and `solve_s` + `plan_s`, medians. Also the difference of the results as a part of the
peak of the column, at the times of the run without the pass: largest / RMS, of the worst column.
"""

import argparse
import csv
import json
import pathlib
import shutil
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


def table(file):
    """Header and columns of a result file."""
    with open(file, encoding="utf-8") as f:
        rows = list(csv.reader(f))
    return rows[0], [[float(v) for v in c] for c in zip(*rows[1:])]


def at_times(times, column, wanted):
    """`column` on straight lines between its rows, at the ascending times `wanted`."""
    k = 0
    for t in wanted:
        while k + 2 < len(times) and times[k + 1] < t:
            k += 1
        step = times[k + 1] - times[k]
        share = (t - times[k]) / step if step > 0 else 1.0
        yield column[k] + share * (column[k + 1] - column[k])


def difference(a, b):
    """Largest and RMS difference of two result files, relative to the peak of each column."""
    (head, x), (other, y) = table(a), table(b)
    if head != other:
        raise SystemExit(f"{a}: other columns")
    worst = rms = 0.0
    for ca, cb in zip(x[1:], y[1:]):
        peak = max(map(abs, ca))
        if peak > 0:
            values = cb if x[0] == y[0] else at_times(y[0], cb, x[0])
            errors = [abs(p - q) / peak for p, q in zip(ca, values)]
            worst = max(worst, max(errors))
            rms = max(rms, (sum(e * e for e in errors) / len(errors)) ** 0.5)
    return f"{worst:.1e} / {rms:.1e}"


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    p.add_argument("program")
    p.add_argument("--runs", type=int, default=7)
    p.add_argument("--more", nargs="*", default=[])
    a = p.parse_args()
    circuits = {name: (text, None) for name, text in generated().items()}
    for f in a.more:
        path = pathlib.Path(f)
        name = path.stem if path.stem != "circuit" else path.parent.name
        circuits[name] = (path.read_text(encoding="utf-8"), path.parent)
    print("| Circuit | Merged | plan + solve ms 0 / 1 | compute ms 0 / 1 "
          "| Difference max / RMS |")
    print("|---|---|---|---|---|")
    with tempfile.TemporaryDirectory() as root:
        for name, (text, source) in circuits.items():
            folder = pathlib.Path(root, name)
            if source:  # a netlist can read files next to it
                shutil.copytree(source, folder)
            else:
                folder.mkdir()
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
            print(f"| `{name}` | {times[1][0][1]} | {solve[0]:.2f} / {solve[1]:.2f} "
                  f"| {total[0]:.2f} / {total[1]:.2f} | {difference(*outs)} |", flush=True)


if __name__ == "__main__":
    main()
