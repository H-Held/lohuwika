# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Target values of generic_targets.json from the closed formulas (LoHuWiKa#212).

Run from this folder: python3 generic_targets.py > generic_targets.json
Standard library only. Never reads a simulator result. Formulas and derivations:
README.md. DC targets in exact rational arithmetic, rounded once to float.
"""

import json
import math
from fractions import Fraction as F

# Tolerance rules and run settings (README.md, "Tolerances").
RULES = {
    "dc_rel_limit": 1e-9,
    "rail_abs_limit": 1e-12,
    "min_points": 200,
    "points": 250,
    "stop_in_tau": 5,
    "reltol": 1e-4,
    "abstol": 1e-9,
    "wrong_result_factor": 1.001,
    "wrong_tau_factor": 1.01,
    "formula_check_rel": 1e-12,
}

# generic_opamp parameter sets (R4). s4_limit: a_ol and gbw at their minimum.
OPAMP_SETS = [
    {"name": "s1_default", "a_ol": 1e5, "gbw": 1e6, "r_out": 50.0, "v_headroom": 1.5},
    {"name": "s2_fast", "a_ol": 2e4, "gbw": 1e7, "r_out": 10.0, "v_headroom": 0.8},
    {"name": "s3_rail_to_rail", "a_ol": 1e6, "gbw": 1e5, "r_out": 0.0, "v_headroom": 0.0},
    {"name": "s4_limit", "a_ol": 1.0, "gbw": 1.0, "r_out": 50.0, "v_headroom": 2.0},
]

INVERTING = {"vin": 0.5, "rin": 100.0, "rf": 1000.0, "vpos": 15.0, "vneg": -15.0}
BUFFER = {"vin": 0.1, "vpos": 15.0, "vneg": -15.0}
RAIL = {"vd": 100.0, "vpos": 12.0, "vneg": -5.0}


def inverting(s):
    a, r = F(s["a_ol"]), F(s["r_out"])
    rin, rf, vin = F(INVERTING["rin"]), F(INVERTING["rf"]), F(INVERTING["vin"])
    out = -(a * rf - r) / (a * rin + rin + rf + r) * vin
    # Linear range: out and the source behind r_out inside the rails minus headroom.
    vn = vin * (rf + r) / (rin * (1 + a) + rf + r)
    swing = F(INVERTING["vpos"]) - F(s["v_headroom"])
    assert abs(out) < swing and abs(a * vn) < swing, s["name"]
    return float(out)


def buffer(s):
    a = s["a_ol"]
    y_inf = BUFFER["vin"] * a / (1 + a)
    assert abs(y_inf) < BUFFER["vpos"] - s["v_headroom"], s["name"]
    return {"y_inf": y_inf, "k": -y_inf, "tau": a / ((1 + a) * 2 * math.pi * s["gbw"])}


def rail(s):
    mid = (RAIL["vpos"] + RAIL["vneg"]) / 2
    high, low = RAIL["vpos"] - s["v_headroom"], RAIL["vneg"] + s["v_headroom"]
    # The input asks beyond both limits.
    assert s["a_ol"] * RAIL["vd"] + mid > high and -s["a_ol"] * RAIL["vd"] + mid < low
    return {"high": high, "low": low}


# R5 parts.
DIVIDER = {"v": 1.0}
DIVIDER_SETS = [
    {"name": "d1", "r1": 10.0, "r2": 20.0},
    {"name": "d2", "r1": 47.0, "r2": 33.0},
    {"name": "d3_limit", "r1": 1e-6, "r2": 1.0},
]
INDUCTOR = {"v": 1.0, "rs": 10.0}
INDUCTOR_SETS = [
    {"name": "l1", "inductance": 10e-6, "dcr": 0.05},
    {"name": "l2", "inductance": 1e-3, "dcr": 2.0},
    {"name": "l3_limit", "inductance": 100e-9, "dcr": 1e-6},
]
CAP_ESR = {"v": 2.0, "rs": 1000.0}
CAP_ESR_SETS = [
    {"name": "c1", "capacitance": 100e-9, "esr": 0.02},
    {"name": "c2", "capacitance": 1e-6, "esr": 10.0},
    {"name": "c3_limit", "capacitance": 10e-12, "esr": 1e-6},
]
CAP_INIT = {"v": 2.0, "rs": 1000.0}
CAP_INIT_SETS = [
    {"name": "i1", "capacitance": 1e-6, "v_initial": 0.5},
    {"name": "i2", "capacitance": 100e-9, "v_initial": -1.0},
    {"name": "i3", "capacitance": 47e-9, "v_initial": 3.0},
]
SWITCH = {"i": 1e-3, "v_control": 10.0}
SWITCH_SETS = [
    {"name": "w1", "r_on": 0.1, "r_off": 100.0},
    {"name": "w2_limit", "r_on": 1e-6, "r_off": 1.0},
    {"name": "w3", "r_on": 5.0, "r_off": 50.0},
]


def divider(s):
    return float(F(DIVIDER["v"]) * F(s["r2"]) / (F(s["r1"]) + F(s["r2"])))


def inductor(s):
    r = INDUCTOR["rs"] + s["dcr"]
    v = INDUCTOR["v"]
    return {"y_inf": v * s["dcr"] / r, "k": v * INDUCTOR["rs"] / r, "tau": s["inductance"] / r}


def cap_esr(s):
    r = CAP_ESR["rs"] + s["esr"]
    v = CAP_ESR["v"]
    return {"y_inf": v, "k": -v * CAP_ESR["rs"] / r, "tau": r * s["capacitance"]}


def cap_init(s):
    v = CAP_INIT["v"]
    return {"y_inf": v, "k": s["v_initial"] - v, "tau": CAP_INIT["rs"] * s["capacitance"]}


def switch(s):
    i = F(SWITCH["i"])
    return {"on": float(i * F(s["r_on"])), "off": float(i * F(s["r_off"]))}


def with_targets(sets, f):
    return [dict(s, want=f(s)) for s in sets]


def main():
    out = {
        "rules": RULES,
        "opamp": {
            "sets": OPAMP_SETS,
            "inverting": dict(INVERTING, want={s["name"]: inverting(s) for s in OPAMP_SETS}),
            "buffer": dict(BUFFER, want={s["name"]: buffer(s) for s in OPAMP_SETS}),
            "rail": dict(RAIL, want={s["name"]: rail(s) for s in OPAMP_SETS}),
        },
        "resistor_divider": dict(DIVIDER, sets=with_targets(DIVIDER_SETS, divider)),
        "inductor_step": dict(INDUCTOR, sets=with_targets(INDUCTOR_SETS, inductor)),
        "capacitor_esr_step": dict(CAP_ESR, sets=with_targets(CAP_ESR_SETS, cap_esr)),
        "capacitor_initial": dict(CAP_INIT, sets=with_targets(CAP_INIT_SETS, cap_init)),
        "switch_states": dict(SWITCH, sets=with_targets(SWITCH_SETS, switch)),
    }
    print(json.dumps(out, indent=2))


if __name__ == "__main__":
    main()
