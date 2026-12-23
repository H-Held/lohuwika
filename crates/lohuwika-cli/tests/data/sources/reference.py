#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values for tests/sources.rs (LoHuWiKa#016), without the simulator.

Closed formulas, open-circuit voltages from the shipped CSV files, an own Runge-Kutta
integration for a run with charge, rest and discharge. Plain Python, no packages.
    python3 reference.py > reference.json
"""
import json
import math
import os

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "../../../../../library/parts/sources/data")
IDS = ["li_nmc", "li_lfp", "lead_acid", "nimh", "primary_alkaline"]


def curve(name):
    rows = [r.split(",") for r in open(f"{DATA}/generic_battery_{name}.csv") if r[0] != "#"]
    return [tuple(map(float, r)) for r in rows[2:]]


def at(table, soc, column=1):
    """Straight line between the points."""
    for a, b in zip(table, table[1:]):
        if soc <= b[0]:
            return a[column] + (soc - a[0]) / (b[0] - a[0]) * (b[column] - a[column])
    return table[-1][column]


def area(table, soc):
    """Integral of the open-circuit voltage from 0, from the voltage column alone."""
    total = 0.0
    for a, b in zip(table, table[1:]):
        end = min(soc, b[0])
        if end > a[0]:
            total += (end - a[0]) * (a[1] + at(table, end)) / 2
    return total


NMC = dict(capacity=2.0, r0=0.03, r1=0.015, c1=1000.0, r2=0.02, c2=5000.0, eta=0.99, b=2000.0, loss=2.0)
SERIES, PARALLEL, START, TEMPERATURE = 2, 2, 0.7, 0.0
R0 = NMC["r0"] * math.exp(NMC["b"] * (1 / (TEMPERATURE + 273.15) - 1 / 298.15))


def current(t):
    """Pack current: 4 A out, rest, 2 A in, edges of 1 s."""
    points = [(0, 0), (1, 4), (600, 4), (601, 0), (900, 0), (901, -2), (1500, -2)]
    for (a, x), (b, y) in zip(points, points[1:]):
        if t <= b:
            return x + (t - a) / (b - a) * (y - x)
    return points[-1][1]


def slope(t, s):
    i = current(t) / PARALLEL
    soc, one, two = s
    m = NMC
    rate = i if i > 0 else m["eta"] * i
    lost = m["loss"] / 100 / (30 * 86400)
    return (-rate / (3600 * m["capacity"]) - lost, (i - one / m["r1"]) / m["c1"], (i - two / m["r2"]) / m["c2"])


def run(times, h):
    table = curve("li_nmc")
    s, out = (START, 0.0, 0.0), []
    for k in range(round(times[-1] / h) + 1):
        t = k * h
        if any(abs(t - w) < h / 2 for w in times):
            i = current(t)
            volts = SERIES * (at(table, s[0]) - s[1] - s[2] - R0 * i / PARALLEL)
            out.append(dict(t=t, soc=s[0], v_term=volts, v_rc1=SERIES * s[1], v_rc2=SERIES * s[2],
                            e_remaining_wh=SERIES * PARALLEL * NMC["capacity"] * area(table, s[0])))
        step = lambda a, d: tuple(x + a * y for x, y in zip(s, d))
        a = slope(t, s)
        b = slope(t + h / 2, step(h / 2, a))
        c = slope(t + h / 2, step(h / 2, b))
        d = slope(t + h, step(h, c))
        s = tuple(x + h / 6 * (p + 2 * q + 2 * r + u) for x, p, q, r, u in zip(s, a, b, c, d))
    return out


def main():
    curves = {n: curve(n) for n in IDS}
    nmc = curves["li_nmc"]
    times = [10, 100, 599, 650, 899, 950, 1500]
    fine, coarse = run(times, 0.05), run(times, 0.1)
    for x, y in zip(fine, coarse):
        assert all(abs(x[k] - y[k]) < 1e-7 for k in x), (x, y)
    # C14: 2 A from soc 0.8, after 10 time constants of the slow pair.
    settle = 10 * NMC["r2"] * NMC["c2"]
    late = 0.8 - 2 * settle / 7200
    cold = math.exp(2000 * (1 / 263.15 - 1 / 298.15))
    print(json.dumps(dict(
        ocv={n: {f"{s:g}": at(c, s) for s in (0, 0.2, 0.5, 0.8, 1)} for n, c in curves.items()},
        discharge=dict(soc=1 - 2 * 1800 / (3600 * 2), q_ah=1.0, ocv=at(nmc, 0.5)),
        step=dict(v_first=at(nmc, 0.8) - 2 * 0.03, settle=settle, soc_settled=late,
                  v_settled=at(nmc, late) - 2 * (0.03 + 0.015 + 0.02)),
        charge_soc=0.2 + 0.95 * 1800 / (3600 * 2),
        peukert_soc=1 - 0.1 * 20 ** 0.2,
        cold_drop=0.03 * cold,
        energy_wh=2 * (area(nmc, 1) - area(nmc, 0.5)),
        profile=fine), indent=1))


main()
