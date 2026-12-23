#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values of generic_wind_turbine (LoHuWiKa#237), written to reference.json.
Independent of the engine: own integration (Runge-Kutta, 4th order) of the speed. The current follows
the speed without delay: L / R of the generator is below 5 ms, the speed changes over seconds.
"""

import json
import math
from pathlib import Path

RHO, R, CP_MAX, L_OPT, L_WIDTH, CQ_START = 1.225, 0.75, 0.42, 7.0, 7.0, 0.03
K_E, R_GEN, FRICTION, V_DIODE = 0.3, 1.0, 0.01, 0.8


def cp_curve(tsr):
    return max(0.0, CP_MAX * (1 - ((tsr - L_OPT) / L_WIDTH) ** 2))


def torque(w, v, p_rated):
    if v == 0:
        return 0.0
    tsr = w * R / v
    half = cp_curve(0.5) / 0.5
    cq = cp_curve(tsr) / tsr if tsr >= 0.5 else CQ_START + (half - CQ_START) * tsr / 0.5
    t = 0.5 * RHO * math.pi * R**3 * v * v * cq
    return min(t, p_rated / w) if w > 0 else t


def amps(w, load, diode):
    return max(0.0, K_E * w - diode) / (R_GEN + load)


def run(load, stop, wind, inertia=2.0, diode=0.0, p_rated=math.inf, h=1e-3):
    """Speed and energy in Wh at `stop`, and the values there."""

    def rates(t, w):
        i = amps(w, load, diode)
        return (torque(w, wind(t), p_rated) - K_E * i - FRICTION * w) / inertia, i * i * load

    w = e = 0.0
    for n in range(round(stop / h)):
        t = n * h
        a, pa = rates(t, w)
        b, pb = rates(t + h / 2, w + h / 2 * a)
        c, pc = rates(t + h / 2, w + h / 2 * b)
        d, pd = rates(t + h, w + h * c)
        w += h / 6 * (a + 2 * b + 2 * c + d)
        e += h / 6 * (pa + 2 * pb + 2 * pc + pd)
    v = wind(stop)
    i = amps(w, load, diode)
    t = torque(w, v, p_rated)
    return {
        "speed_rotor": w,
        "tsr": w * R / v,
        "i_out": i,
        "v_out": i * load,
        "torque_aero": t,
        "p_aero": t * w,
        "p_gen_elec": i * i * load,
        "p_loss_gen": i * i * R_GEN + i * diode,
        "p_friction": FRICTION * w * w,
        "e_out_wh": e / 3600,
    }


def ramp(t):
    return min(12.0, 8.0 + 0.4 * t)


out = {
    "from_standstill": {str(t): run(50, t, lambda _: 8.0) for t in (2, 5, 300)},
    "light_rotor": run(50, 5, lambda _: 8.0, inertia=0.01, h=1e-4),
    "light_rotor_rectifier": run(5, 5, lambda _: 8.0, inertia=0.01, diode=V_DIODE, h=1e-4),
    "ramp": run(5, 20, ramp),
    "power_limit": run(1, 120, lambda _: 14.0, p_rated=500.0),
    "no_power_limit": run(1, 120, lambda _: 14.0),
}
path = Path(__file__).with_name("reference.json")
path.write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8", newline="\n")
