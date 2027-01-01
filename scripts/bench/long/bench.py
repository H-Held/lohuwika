# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Long runs (LoHuWiKa#364): where the wall time goes, for one or more `lohuwika` binaries.

    python scripts/bench/long/bench.py <lohuwika> [<lohuwika> ...] [--runs 5] [--stop 2]
        [--emulator <lohuwika-emu> --firmware <pwm.hex> --folder <checkout of lohuwika-emu>]
        [--only <name> ...] [--same]

Circuits: the netlists of this folder. Those named `cosim_...` need the emulator (`--emulator`,
`--firmware`; `--folder` is where it finds its downloads) or have to be left out with `--only`.
The binaries run in turn, one process at a time. The table has the medians in seconds. The parts
have to add up to the wall time that this script measures within 5 %, else it is an error.
`--same`: also compare the CSV files of all binaries byte for byte.
"""

import argparse
import filecmp
import json
import pathlib
import re
import statistics
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent
PARTS = ["start", "solver", "exchange", "emulator", "output"]
CONFIG = """[[endpoint]]
name = "u1"
address = "{address}"
timeout_ms = 60000

[[endpoint.pin]]
pin = "PD6"
net = "pin"
mode = "out"
v_high = 5.0
v_low = 0.0
r_out = 25.0
"""


def fail(text):
    sys.exit(f"bench: error: {text}")


def netlist(name, stop):
    """The netlist with another stop time."""
    text, n = re.subn(
        r"^(\.tran \S+) 2$", rf"\g<1> {stop}", (HERE / f"{name}.cir").read_text("utf-8"), flags=re.M
    )
    if n != 1:
        fail(f"{name}.cir: no line .tran <step> 2")
    return text


def serve(args):
    """A running emulator and its address."""
    command = [args.emulator, "serve", "--target", "atmega328p", "--firmware", args.firmware]
    p = subprocess.Popen(command, cwd=args.folder, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    line = p.stdout.readline()
    found = re.search(r"tcp:\S+", line)
    if not found:
        p.kill()
        fail(f"emulator: {line.strip() or 'no address'}")
    return p, found[0]


def run(binary, name, args, folder, output):
    """The parts of one run in seconds and the counters."""
    (folder / f"{name}.cir").write_text(netlist(name, args.stop), "utf-8")
    command = [binary, "run", "--timing", "-o", output, folder / f"{name}.cir"]
    emulator = None
    if name.startswith("cosim_"):
        emulator, address = serve(args)
        (folder / "cosim.toml").write_text(CONFIG.format(address=address), "utf-8")
        command += ["--cosim", folder / "cosim.toml"]
    begin = time.perf_counter()
    r = subprocess.run(command, capture_output=True, text=True)
    wall = time.perf_counter() - begin
    if emulator:
        try:
            emulator.wait(10)
        except subprocess.TimeoutExpired:
            emulator.kill()
    if r.returncode:
        fail(f"{binary} {name}: exit {r.returncode}: {r.stderr.strip()}")
    t = json.loads(r.stderr.strip().splitlines()[-1])
    if "exchange_s" not in t:
        # Before LoHuWiKa#364 all of a co-simulation was `solve_s`.
        t["exchange_s"] = t["emulator_s"] = 0.0
    out = {
        "start": t["read_s"] + t["parse_s"] + t["plan_s"],
        "solver": t["solve_s"],
        "exchange": t["exchange_s"],
        "emulator": t["emulator_s"],
        "output": t["output_s"],
        "wall": wall,
    }
    off = sum(out[k] for k in PARTS) / wall - 1
    if abs(off) > 0.05 and wall > 0.2:
        fail(f"{binary} {name}: the parts are {off:+.1%} off the wall time: {out}")
    return out, t


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("binaries", nargs="+", type=pathlib.Path)
    p.add_argument("--runs", type=int, default=5)
    p.add_argument("--stop", default="2")
    p.add_argument("--emulator", type=pathlib.Path)
    p.add_argument("--firmware", type=pathlib.Path)
    p.add_argument("--folder", type=pathlib.Path)
    p.add_argument("--only", action="append")
    p.add_argument("--same", action="store_true")
    args = p.parse_args()
    names = sorted(f.stem for f in HERE.glob("*.cir"))
    for n in args.only or []:
        if n not in names:
            fail(f"no netlist {n}; there are {', '.join(names)}")
    names = [n for n in names if not args.only or n in args.only]
    # Everything is checked before the first run: no table with gaps.
    wanted = [("lohuwika", b) for b in args.binaries]
    if any(n.startswith("cosim_") for n in names):
        wanted += [("emulator", args.emulator), ("firmware", args.firmware)]
    for what, path in wanted:
        if path is None:
            fail(f"--{what} is missing; the co-simulation needs it")
        if not path.is_file():
            fail(f"{what} {path} not found")
    args.binaries = [b.resolve() for b in args.binaries]
    if args.emulator:
        args.emulator, args.firmware = args.emulator.resolve(), args.firmware.resolve()

    print(f"{args.stop} s simulated, median of {args.runs}, seconds")
    head = ["circuit", "binary", *PARTS, "wall", "accepted", "solver of the run"]
    print("| " + " | ".join(head) + " |\n" + "|---" * len(head) + "|")
    with tempfile.TemporaryDirectory(prefix="lohuwika-long-") as d:
        folder = pathlib.Path(d)
        for name in names:
            seen = [[] for _ in args.binaries]
            for _ in range(args.runs):
                for k, b in enumerate(args.binaries):
                    seen[k].append(run(b, name, args, folder, folder / f"{k}.csv"))
                if args.same and not all(
                    filecmp.cmp(folder / "0.csv", folder / f"{k}.csv", False) for k in range(1, len(seen))
                ):
                    fail(f"{name}: the CSV files differ")
            for k, all_runs in enumerate(seen):
                mid = [statistics.median(r[0][c] for r in all_runs) for c in [*PARTS, "wall"]]
                t = all_runs[-1][1]
                cells = [name, str(k + 1), *(f"{v:.3f}" for v in mid), str(t["accepted"]), t["solver"]]
                print("| " + " | ".join(cells) + " |", flush=True)


if __name__ == "__main__":
    main()
