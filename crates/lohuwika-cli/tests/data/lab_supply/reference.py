#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values of generic_power_supply_lab (LoHuWiKa#235), written to reference.json.

Independent of the engine: the load line v = i * R is cut with the characteristic of the
supply by bisection. Characteristic, v0 set voltage, L limit, w = knee * L:

    i(v) = -w * ln(exp(-u / w) + exp(-L / w)),   u = (v0 - v) / r_out

This is the smooth minimum of u and L. The part file writes the same function as
min(u, L) - w * ln(1 + exp(-|u - L| / w)).
"""

import json
import math
from pathlib import Path

V0, LIMIT, R_OUT, KNEE = 12.0, 1.0, 5e-3, 0.01


def current(v):
    w = KNEE * LIMIT
    u = (V0 - v) / R_OUT
    a, b = -u / w, -LIMIT / w
    top = max(a, b)
    return -w * (top + math.log(math.exp(a - top) + math.exp(b - top)))


def operating_point(ohms):
    low, high = 0.0, V0
    for _ in range(200):
        v = (low + high) / 2
        if current(v) > v / ohms:
            low = v
        else:
            high = v
    v = (low + high) / 2
    return {"v_out": v, "i_out": v / ohms, "mode": 2 if (V0 - v) / R_OUT > LIMIT else 1}


# Constant voltage without a limit, checked against the bisection.
ideal = V0 * 100 / (100 + R_OUT)
assert abs(operating_point(100)["v_out"] / ideal - 1) < 1e-9

out = {
    "loads": {str(r): operating_point(r) for r in (100, 20, 14, 12, 10, 5)},
    "slew_time_0_to_10_v": 10 / 10e3,
}
path = Path(__file__).with_name("reference.json")
path.write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8", newline="\n")
