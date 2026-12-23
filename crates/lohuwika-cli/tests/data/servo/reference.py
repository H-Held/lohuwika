#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values of generic_servo_hobby (LoHuWiKa#233), written to reference.json.
Independent of the engine. Times in s, angles in deg, speeds in deg/s.
"""

import json
import math
from pathlib import Path

V, SPEED, KP, DEADBAND, T_STALL, INERTIA = 5.0, 300.0, 20.0, 0.5, 0.2, 1e-4
I_IDLE, I_MOVE, I_STALL = 10e-3, 0.5, 1.0


def travel(way, left):
    """Time from the start until `left` deg of a way of `way` deg are left."""
    knee = SPEED / KP
    if left >= knee:
        return (way - left) / SPEED
    return (way - knee) / SPEED + math.log(knee / left) / KP


def slip(load, t):
    """Way after `t` of a stalled servo that `load` turns: J dw/dt = load - T_STALL (1 + w / SPEED)."""
    tau = INERTIA * math.radians(SPEED) / T_STALL
    end = SPEED * (load / T_STALL - 1)
    return end * (t - tau * (1 - math.exp(-t / tau)))


def powers(load, speed):
    """Supply power, mechanical power and heat of a moving servo."""
    amps = I_IDLE + I_MOVE * speed / SPEED + I_STALL * load / T_STALL
    mech = load * math.radians(speed)
    return {"i_supply": amps, "p_supply": V * amps, "p_mech": mech, "p_loss": V * amps - mech}


out = {
    "travel_180_to_90_percent": travel(180, 18),
    "travel_180": travel(180, DEADBAND * 0.999),
    "stalled_0_3_nm": {
        "after_3_ms": 90 - slip(0.3, 3e-3),
        "after_100_ms": 90 - slip(0.3, 0.1),
    },
    "moving_0_1_nm": powers(0.1, SPEED),
}
path = Path(__file__).with_name("reference.json")
path.write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8", newline="\n")
