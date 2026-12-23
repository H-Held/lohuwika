#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values of generic_solar_panel (LoHuWiKa#236), written to reference.json.

Independent of the engine: every substring is solved for its voltage at a given current by
bisection, the module is the sum of the three. The maximum power point is a search over the current.
"""

import json
import math
from pathlib import Path

K_Q = 1.380649e-23 / 1.602176634e-19  # V/K
T0 = 298.15
VOC, ISC, VMP, IMP, CELLS = 37.0, 9.0, 30.0, 8.3, 60
N, R_SH, TC_ISC, EG, AREA, I_BYPASS, R_BYPASS = 1.3, 500.0, 0.0005, 1.12, 1.6, 1e-6, 5e-3
VT_ENGINE = 0.02585  # V, thermal voltage of the diode element of the engine

A0 = N * CELLS * K_Q * T0
I0 = (ISC - VOC / R_SH) / math.expm1(VOC / A0)
RS = (A0 * math.log((ISC - IMP - VMP / R_SH) / I0 + 1) - VMP) / IMP


def solve(f, low, high):
    """Zero of a falling function."""
    for _ in range(60):
        mid = (low + high) / 2
        if f(mid) > 0:
            low = mid
        else:
            high = mid
    return (low + high) / 2


def substring(amps, light, celsius, bypass):
    """Voltage of one third of the module at the current `amps`, and the bypass current."""
    t = celsius + 273.15
    a = N * CELLS / 3 * K_Q * t
    i0 = I0 * (t / T0) ** 3 * math.exp(EG / (N * K_Q) * (1 / T0 - 1 / t))
    ph = ISC * light / 1000 * (1 + TC_ISC * (celsius - 25))

    def cell(v_j):
        return ph - i0 * math.expm1(v_j / a) - v_j / (R_SH / 3)

    def diode(i):
        return VT_ENGINE * math.log(i / I_BYPASS + 1) + i * R_BYPASS

    def terminal(i_cell):
        v_j = solve(lambda v: cell(v) - i_cell, -2e3, 60.0)
        return v_j - i_cell * RS / 3

    # Lit cells: the bypass diode blocks (its 1 uA is left out).
    if not bypass or terminal(amps) >= 0:
        return terminal(amps), 0.0
    # Share of the cells: the rest of the current flows through the bypass diode.
    i_cell = solve(lambda i: terminal(i) + diode(amps - i), 0.0, amps)
    return terminal(i_cell), amps - i_cell


def module(amps, light=1000, celsius=25, shades=(1, 1, 1), bypass=False):
    parts = [substring(amps, light * s, celsius, bypass) for s in shades]
    return sum(p[0] for p in parts), sum(1 for p in parts if p[1] > 0.01 * ISC)


def point(light=1000, celsius=25, shades=(1, 1, 1), bypass=False):
    """voc, isc and the maximum power point."""
    args = (light, celsius, shades, bypass)
    top = ISC * light / 1000 * 1.1
    isc = solve(lambda i: module(i, *args)[0], 0.0, top)
    best = max((module(i, *args)[0] * i, i) for i in (isc * k / 60 for k in range(1, 60)))
    step = isc / 60
    for _ in range(25):
        trial = [best[1] + step * d for d in (-1, -0.5, 0.5, 1)]
        best = max([best] + [(module(i, *args)[0] * i, i) for i in trial])
        step /= 1.5
    v, n = module(best[1], *args)
    voc = module(0.0, *args)[0]
    return {"voc": voc, "isc": isc, "pmp": best[0], "vmp": v, "imp": best[1], "n_bypass": n}


out = {
    "i0": I0,
    "rs": RS,
    "stc": point(),
    "light_200": point(light=200),
    "hot_50": point(celsius=50),
    "cold_10": point(celsius=-10),
    "one_dark": point(shades=(1, 1, 0), bypass=True),
    "one_half": point(shades=(1, 1, 0.5), bypass=True),
}
path = Path(__file__).with_name("reference.json")
path.write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8", newline="\n")
