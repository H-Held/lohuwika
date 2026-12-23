#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values for tests/motors.rs (LoHuWiKa#014), without the simulator.

Closed formulas for the steady state, an own Runge-Kutta integration for the transient.
Plain Python, no packages. Write the result again with
    python3 reference.py > reference.json
"""
import json
import math

# The motor of the checks: SI units.
M = dict(r_winding=1.2, l_winding=1e-3, k_e=0.03, k_t=0.03, friction=1e-5, inertia=1e-4)
VOLTS = 12.0
LOAD = 0.02


def speed(volts, load, m=M):
    """R8: v = R i + k_e w and k_t i = b w + load."""
    r, k_e, k_t, b = m["r_winding"], m["k_e"], m["k_t"], m["friction"]
    return (volts - r * load / k_t) / (k_e + r * b / k_t)


def current(volts, load, m=M):
    return (m["friction"] * speed(volts, load, m) + load) / m["k_t"]


def balance(volts, load, m=M):
    """Powers of the steady state, each from its own law."""
    w, i = speed(volts, load, m), current(volts, load, m)
    return dict(p_el=volts * i, p_loss_cu=m["r_winding"] * i * i, p_loss_fric=m["friction"] * w * w,
                p_mech=load * w, efficiency=100 * load * w / (volts * i))


FULL = dict(M, v_brush=0.8, t_coulomb=0.002, tc_cu=0.0039, r_th=2.0, c_th=0.5, ambient=35.0)


def slope(state, load):
    """Derivatives of current, speed, angle, temperature rise; all features on."""
    m = FULL
    i, w, _, rise = state
    r = m["r_winding"] * (1 + m["tc_cu"] * (m["ambient"] + rise - 20))
    brush = math.copysign(m["v_brush"], i) if i else m["v_brush"]
    torque = m["k_t"] * i - m["friction"] * w - m["t_coulomb"] * math.tanh(w / 0.5) - load
    return ((VOLTS - r * i - brush - m["k_e"] * w) / m["l_winding"], torque / m["inertia"], w,
            (r * i * i - rise / m["r_th"]) / m["c_th"])


def transient(times, h):
    """Fourth-order Runge-Kutta from rest; the load LOAD comes at 0.5 s."""
    s, out = (0.0, 0.0, 0.0, 0.0), []
    for k in range(round(times[-1] / h) + 1):
        t = k * h
        for want in times:
            if abs(t - want) < h / 2:
                out.append(dict(t=want, i_arm=s[0], speed=s[1], angle=s[2],
                                temp_winding=FULL["ambient"] + s[3]))
        load = LOAD if t > 0.5 - h / 2 else 0.0
        step = lambda a, d: tuple(x + a * y for x, y in zip(s, d))
        a = slope(s, load)
        b = slope(step(h / 2, a), load)
        c = slope(step(h / 2, b), load)
        d = slope(step(h, c), load)
        s = tuple(x + h / 6 * (p + 2 * q + 2 * r + u) for x, p, q, r, u in zip(s, a, b, c, d))
    return out


def main():
    times = [0.002, 0.05, 0.2, 0.49, 0.6, 1.0, 2.0]
    fine, coarse = transient(times, 1e-5), transient(times, 2e-5)
    # The integration is exact far below the tolerance of the test.
    for x, y in zip(fine, coarse):
        assert all(abs(x[k] - y[k]) <= 1e-7 * abs(x[k]) + 1e-9 for k in x), (x, y)
    loaded = balance(VOLTS, LOAD)
    parts = loaded["p_loss_cu"] + loaded["p_loss_fric"] + loaded["p_mech"]
    assert abs(loaded["p_el"] - parts) < 1e-12 * loaded["p_el"]
    r, k_e, k_t, b, j = (M[k] for k in ("r_winding", "k_e", "k_t", "friction", "inertia"))
    print(json.dumps(dict(
        volts=VOLTS, load=LOAD, motor=M, full=FULL,
        speed_no_load=speed(VOLTS, 0.0), speed_loaded=speed(VOLTS, LOAD),
        current_loaded=current(VOLTS, LOAD), powers_loaded=loaded,
        speed_reverse=speed(-VOLTS, -LOAD),
        tau_m=j * r / (k_t * k_e + r * b), stall_current=VOLTS / r,
        v_brush=1.0, speed_brush=speed(VOLTS - 1.0, 0.0),
        thermal=dict(power=5.0, r_th=2.0, c_th=10.0, end=20 + 5.0 * 2.0,
                     at_5_tau=20 + 5.0 * 2.0 * (1 - math.exp(-5)),
                     ohms_at_5_tau=r * (1 + 0.0039 * 10 * (1 - math.exp(-5)))),
        transient=fine), indent=1))


main()
