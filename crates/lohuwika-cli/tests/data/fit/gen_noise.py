# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Makes measurement_clean.csv and measurement_noisy.csv of LoHuWiKa#013.

lohuwika run motor.cir --library ../../../../../library -o motor.csv
python3 gen_noise.py motor.csv

clean: 200 points over 0.5 s, straight lines between the rows of the run.
noisy: the same plus Gaussian noise of 1 % of the RMS of each column, seed 1.
"""

import csv
import random
import sys

POINTS = 200
STOP = 0.5
COLUMNS = {"current[A]": "i(x1.lw)", "speed[rad/s]": "v(x1.omega)"}
NOISE = 0.01

with open(sys.argv[1], newline="") as f:
    rows = list(csv.DictReader(f))
rows = [{k.lower(): float(v) for k, v in r.items()} for r in rows]


def at(name, t):
    for a, b in zip(rows, rows[1:]):
        if b["time"] >= t:
            part = (t - a["time"]) / (b["time"] - a["time"])
            return a[name] + part * (b[name] - a[name])
    return rows[-1][name]


times = [STOP * (k + 1) / POINTS for k in range(POINTS)]
clean = [[at(name, t) for t in times] for name in COLUMNS.values()]


def write(file, note, columns):
    with open(file, "w", newline="\n") as f:
        f.write(f"# Synthetic: {note}, see gen_noise.py\n")
        f.write(",".join(["time[s]", *COLUMNS]) + "\n")
        for t, *values in zip(times, *columns):
            f.write(",".join(f"{v:.10g}" for v in [t, *values]) + "\n")


write("measurement_clean.csv", "run of motor.cir", clean)
source = random.Random(1)
noisy = []
for column in clean:
    rms = (sum(v * v for v in column) / len(column)) ** 0.5
    noisy.append([v + source.gauss(0, NOISE * rms) for v in column])
write("measurement_noisy.csv", "run of motor.cir with 1 % noise", noisy)
