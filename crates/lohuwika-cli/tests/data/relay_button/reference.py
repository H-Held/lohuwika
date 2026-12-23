#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values of generic_relay and generic_button_push (LoHuWiKa#015), written to
reference.json. Independent of the engine. Times in s.
"""

import json
import math
from pathlib import Path

R, L, V_ON, V_OFF, T_ON, T_OFF = 360.0, 0.5, 8.0, 2.0, 7e-3, 3e-3
TAU = L / R
M = 2**31 - 1


def ramp(on, off):
    """Coil voltage t (1 V/s) up to 2 * `on`, then back with 1 V/s; thresholds `on` and `off`.

    On a ramp the current times R is t - TAU + TAU * exp(-t / TAU); after 0.1 s the exponential is 0.
    """
    peak = 2 * on
    up = on + TAU
    # Back: u = peak - x, i R = peak - x + TAU - 2 * TAU * exp(-x / TAU).
    down = peak + (peak - off + TAU)
    return {"pull_in": up, "closes": up + T_ON, "drop_out": down, "opens": down + T_OFF}


def bounce(seed, switches, count=3, time=1e-3):
    """Times after each switch at which the contact toggles; Lehmer generator."""
    x, out = seed, []
    for _ in range(switches):
        x = 16807 * (16807 * x % M) % M
        at, times = 0.0, []
        for _ in range(2 * count):
            at += time / (2 * count) * (0.1 + 0.9 * x / M)
            times.append(at)
            x = 16807 * x % M
        out.append(times)
    return out


out = {
    "ramp": ramp(0.2, 0.1),
    "tau": TAU,
    # 12 V on the coil at 0: the current reaches the threshold; back to 0 V from 12 V.
    "pulse_12_v": {
        "pull_in": TAU * math.log(12 / (12 - V_ON)),
        "drop_out": TAU * math.log(12 / V_OFF),
    },
    "bounce_seed_5": bounce(5, 2),
    "bounce_seed_6": bounce(6, 2),
}
path = Path(__file__).with_name("reference.json")
path.write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8", newline="\n")
