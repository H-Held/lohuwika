#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values of generic_led, generic_led_strip, generic_lamp_incandescent and
generic_potentiometer (LoHuWiKa#234), written to reference.json. Independent of the engine.
"""

import json
import math
from pathlib import Path

VT = 0.02585  # V, thermal voltage of the engine (300 K)


def led_voltage(amps, i_s=3.2e-19, n=2.0, r=2.0):
    """Diode equation with a series resistance."""
    return n * VT * math.log(amps / i_s + 1) + amps * r


def led_thermal(amps, r_th, tc=-2e-3):
    """v = v25 + tc * r_th * amps * v, solved for v; 25 degC ambient."""
    v = led_voltage(amps) / (1 - tc * r_th * amps)
    return {"v_f_now": v, "temp_junction": 25 + r_th * amps * v}


def strip(volts, length=1.0, per_metre=1.2, nominal=12.0, knee=9.0, rail=0.1, dim=1.0):
    """Currents of the 4 segments by fixed-point iteration over the rail drops."""
    r = 2 * rail * length / 4  # both rails of one segment
    amps = [0.0] * 4
    for _ in range(500):
        v, at = volts, []
        for k in range(4):
            v -= r * sum(amps[k:])
            at.append(v)
        g = per_metre * length / 4 * dim / (nominal - knee)
        amps = [g * max(x - knee, 0) for x in at]
    total = sum(amps)
    return {
        "i_total": total,
        "p_total": volts * total,
        "p_led": sum(a * b for a, b in zip(amps, at)),
        "p_rail": sum(r * sum(amps[k:]) ** 2 for k in range(4)),
        "v_end": at[3],
    }


def lamp(volts, stop, step, v_rated=12.0, p_rated=21.0, ratio=12.0, c_th=0.05, ambient=293.15):
    """Filament after a step of the voltage on a cold lamp: Runge-Kutta, fixed steps."""
    r_cold = v_rated**2 / p_rated / ratio
    hot = 293 * ratio ** (1 / 1.2)

    def resistance(t):
        return r_cold * (t / 293) ** 1.2

    def slope(t):
        lost = p_rated * (t**4 - ambient**4) / (hot**4 - ambient**4)
        return (volts**2 / resistance(t) - lost) / c_th

    t = ambient
    for _ in range(round(stop / step)):
        a = slope(t)
        b = slope(t + step / 2 * a)
        c = slope(t + step / 2 * b)
        d = slope(t + step * c)
        t += step / 6 * (a + 2 * b + 2 * c + d)
    return {"temp_filament": t, "current": volts / resistance(t), "resistance": resistance(t)}


def pot(position, law, volts=5.0, total=10e3, end=5.0, wiper=100.0, load=math.inf):
    """Wiper voltage by Thevenin: divider behind the parallel track parts and the wiper."""
    audio = lambda x: (10 ** (2 * x) - 1) / 99
    f = {"linear": lambda x: x, "audio": audio, "reverse": lambda x: 1 - audio(1 - x)}[law](position)
    up, down = total * f + end, total * (1 - f) + end
    open_circuit = volts * down / (up + down)
    source = up * down / (up + down) + wiper
    share = 1.0 if math.isinf(load) else load / (load + source)
    return {"fraction": f, "r_aw": up, "r_wb": down, "v_wiper": open_circuit * share}


hot_kelvin = 293 * 12 ** (1 / 1.2)
out = {
    "led": {
        "v_20ma": led_voltage(20e-3),
        "thermal_20ma": led_thermal(20e-3, 200),
    },
    "strip": {"full": strip(12.0), "dim_03": strip(12.0, dim=0.3)},
    "lamp": {
        "current": 21 / 12,
        "resistance": 12**2 / 21,
        "temp_filament": hot_kelvin,
        "at_10ms": lamp(12.0, 10e-3, 1e-5),
        "at_100ms": lamp(12.0, 100e-3, 1e-5),
    },
    "pot": {
        "linear_03": pot(0.3, "linear"),
        "audio_05_loaded": pot(0.5, "audio", load=10e3),
        "audio_02": pot(0.2, "audio"),
        "reverse_02": pot(0.2, "reverse"),
        "linear_05": pot(0.5, "linear"),
    },
}
path = Path(__file__).with_name("reference.json")
path.write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8", newline="\n")
