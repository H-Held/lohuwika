#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values for tests/motor_stepper.rs (LoHuWiKa#232), without the simulator.

Closed formulas for standstill and for synchronous running, an own Runge-Kutta
integration for full steps. Plain Python, no packages. Write the result again with
    python3 reference.py > reference.json
"""
import json
import math

# The defaults of the part, SI units.
M = dict(r_phase=2.0, l_phase=3e-3, k_m=0.2, steps_per_rev=200, inertia=5e-6, friction=1e-4)
N = M["steps_per_rev"] // 4


def static(i, degrees):
    """R15: torque of the current i in one phase, the rotor `degrees` before its equilibrium."""
    return M["k_m"] * i * math.sin(N * math.radians(degrees))


def synchronous(volts, steps_per_s, load):
    """Sinusoidal voltages cos and sin, seen from the rotor: all quantities are constant.
    v_d = R i_d - w_e L i_q, v_q = R i_q + w_e L i_d + k w, torque = k i_q."""
    r, l, k, b = (M[n] for n in ("r_phase", "l_phase", "k_m", "friction"))
    w = steps_per_s * 2 * math.pi / M["steps_per_rev"]
    x = N * w * l
    i_q = (load + b * w) / k
    # (r i_d - x i_q)^2 + (r i_q + x i_d + k w)^2 = volts^2, the stable solution
    e = r * i_q + k * w
    a2, a1, a0 = r * r + x * x, 2 * (x * e - r * x * i_q), (x * i_q) ** 2 + e * e - volts * volts
    i_d = (-a1 + math.sqrt(a1 * a1 - 4 * a2 * a0)) / (2 * a2)
    v_d, v_q = r * i_d - x * i_q, e + x * i_d
    assert abs(math.hypot(v_d, v_q) - volts) < 1e-12 * volts
    out = dict(speed=w, torque_el=k * i_q, p_el=v_d * i_d + v_q * i_q,
               p_loss_cu=r * (i_d * i_d + i_q * i_q), p_loss_fric=b * w * w, p_mech=load * w)
    assert abs(out["p_el"] - out["p_loss_cu"] - out["p_loss_fric"] - out["p_mech"]) < 1e-12 * volts
    return out


# Full steps from a voltage source: volts, time of a step, time of an edge, number of steps.
RUN = dict(volts=2.0, step=0.01, edge=1e-4, steps=8, load=0.05, t_detent=0.02)


def level(phase, k):
    """Sign of the voltage of a phase in step k: +A, +B, -A, -B."""
    return ((1, 0, -1, 0) if phase == 0 else (0, 1, 0, -1))[k % 4]


def voltage(phase, t):
    k = min(int(t / RUN["step"] + 1e-9), RUN["steps"])
    now = level(phase, k)
    before = level(phase, k - 1) if k else 0
    part = min((t - k * RUN["step"]) / RUN["edge"], 1.0)
    return RUN["volts"] * (before + (now - before) * part)


def slope(t, state, load, detent, v_a, v_b):
    i_a, i_b, w, angle = state
    s, c = math.sin(N * angle), math.cos(N * angle)
    k = M["k_m"]
    torque = k * (i_b * c - i_a * s) - M["friction"] * w - load
    torque -= detent * math.sin(4 * N * angle)
    return ((v_a(t) - M["r_phase"] * i_a + k * w * s) / M["l_phase"],
            (v_b(t) - M["r_phase"] * i_b - k * w * c) / M["l_phase"],
            torque / M["inertia"], w)


def transient(times, h, *motor):
    """Fourth-order Runge-Kutta from rest; the edges lie on the grid."""
    s, out = (0.0, 0.0, 0.0, 0.0), []
    for n in range(round(times[-1] / h) + 1):
        t = n * h
        for want in times:
            if abs(t - want) < h / 2:
                out.append(dict(t=want, i_a=s[0], i_b=s[1], speed=s[2], angle=s[3]))
        step = lambda a, d: tuple(x + a * y for x, y in zip(s, d))
        a = slope(t, s, *motor)
        b = slope(t + h / 2, step(h / 2, a), *motor)
        c = slope(t + h / 2, step(h / 2, b), *motor)
        d = slope(t + h, step(h, c), *motor)
        s = tuple(x + h / 6 * (p + 2 * q + 2 * r + u) for x, p, q, r, u in zip(s, a, b, c, d))
    return out


def main():
    times = [0.002, 0.009, 0.0125, 0.02, 0.035, 0.0515, 0.079, 0.0815, 0.12]
    steps = (RUN["load"], RUN["t_detent"], lambda t: voltage(0, t), lambda t: voltage(1, t))
    fine, coarse = transient(times, 5e-6, *steps), transient(times, 1e-5, *steps)
    # The integration is exact far below the tolerance of the test.
    for x, y in zip(fine, coarse):
        assert all(abs(x[k] - y[k]) <= 1e-5 * abs(x[k]) + 1e-7 for k in x), (x, y)
    # The reference test `detent_brakes_the_first_step` of the part file: 2 V at phase B.
    first = lambda detent: transient([0.002], 1e-6, 0.0, detent, lambda t: 0.0,
                                     lambda t: 2.0 * min(t / 1e-5, 1.0))[0]["i_b"]
    print(json.dumps(dict(
        motor=M, step_deg=360 / M["steps_per_rev"],
        static=dict(i=1.5, degrees=0.9, torque_el=static(1.5, 0.9), holding=M["k_m"] * 1.5),
        synchronous=dict(volts=4.0, steps_per_s=200.0, load=0.1, **synchronous(4.0, 200.0, 0.1)),
        run=RUN, transient=fine,
        first_step=dict(t_detent=0.05, i_b=first(0.05), i_b_without=first(0.0))), indent=1))


main()
