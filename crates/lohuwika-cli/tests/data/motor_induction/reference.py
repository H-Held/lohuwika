#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values for tests/motor_induction.rs (LoHuWiKa#231), without the simulator.

Steady state from the equivalent circuit of one phase, transients from an own Runge-Kutta
integration with the flux linkages of stator and rotor as states (the part uses the stator
currents instead). Plain Python, no packages. Write the result again with
    python3 reference.py > reference.json
"""
import json
import math

HZ = 50.0
W = 2 * math.pi * HZ
# R11: the test machine, reactances at 50 Hz.
M3 = dict(r_s=1.0, r_r=0.8, l_ls=1.5 / W, l_lr=1.5 / W, l_m=40 / W, pole_pairs=2, friction=1e-4,
          inertia=0.02)
# The defaults of generic_motor_ac_1ph, and its capacitor.
M1 = dict(r_s=8.0, r_r=8.0, l_ls=0.02, l_lr=0.02, l_m=0.5, pole_pairs=1, friction=1e-4,
          inertia=1e-3, r_aux=16.0, l_aux=0.04, turns_ratio=1.4)
CAP = 20e-6
# The defaults of generic_motor_ac_3ph.
D3 = dict(M3, l_ls=5e-3, l_lr=5e-3, l_m=0.13)


def circuit(m, s, volts, phases):
    """R11: currents, torque and powers at the slip s; volts = RMS voltage of a winding."""
    sync = W / m["pole_pairs"]
    j = 1j * W
    rotor = m["r_r"] / s + j * m["l_lr"]
    gap = j * m["l_m"] * rotor / (j * m["l_m"] + rotor)
    i_s = volts / (m["r_s"] + j * m["l_ls"] + gap)
    i_r = i_s * gap / rotor
    torque = phases * abs(i_r) ** 2 * m["r_r"] / s / sync
    speed = sync * (1 - s)
    load = torque - m["friction"] * speed
    out = dict(slip=s, torque_el=torque, load=load, speed=speed, i_peak=math.sqrt(2) * abs(i_s),
               p_el=phases * volts * i_s.real, p_loss_cu_s=phases * m["r_s"] * abs(i_s) ** 2,
               p_loss_cu_r=phases * m["r_r"] * abs(i_r) ** 2,
               p_loss_fric=m["friction"] * speed ** 2, p_mech=load * speed)
    losses = out["p_loss_cu_s"] + out["p_loss_cu_r"] + out["p_loss_fric"]
    assert abs(out["p_el"] - losses - out["p_mech"]) < 1e-9 * out["p_el"]
    return out


def breakdown(m, volts, phases):
    """Largest motor torque, from the Thevenin circuit seen by the rotor."""
    z = 1j * W * m["l_m"]
    stator = m["r_s"] + 1j * W * m["l_ls"]
    source = volts * abs(z / (z + stator))
    inner = z * stator / (z + stator) + 1j * W * m["l_lr"]
    slip = m["r_r"] / abs(inner)
    torque = circuit(m, slip, volts, phases)["torque_el"]
    formula = phases * source ** 2 / (2 * W / m["pole_pairs"] * (inner.real + abs(inner)))
    assert abs(torque - formula) < 1e-9 * formula
    return dict(slip=slip, torque=torque)


def rk4(slope, state, times, h):
    """Fourth-order Runge-Kutta; the states at `times`, which lie on the grid."""
    s, out = tuple(state), []
    for n in range(round(times[-1] / h) + 1):
        t = n * h
        if any(abs(t - want) < h / 2 for want in times):
            out.append(s)
        step = lambda a, d: tuple(x + a * y for x, y in zip(s, d))
        a = slope(t, s)
        b = slope(t + h / 2, step(h / 2, a))
        c = slope(t + h / 2, step(h / 2, b))
        d = slope(t + h, step(h, c))
        s = tuple(x + h / 6 * (p + 2 * q + 2 * r + u) for x, p, q, r, u in zip(s, a, b, c, d))
    return out


def currents(psi_s, psi_r, l_s, l_r, l_m):
    """Currents of one axis from its two flux linkages."""
    det = l_s * l_r - l_m * l_m
    return (l_r * psi_s - l_m * psi_r) / det, (l_s * psi_r - l_m * psi_s) / det


# The load rises between two times, so the integration has no jump.
RUN3 = dict(line=400.0, load=40.0, load_from=0.4, load_to=0.41)


def three(t, s):
    """Star, u = sin(wt), v and w 120 and 240 degrees later; with the load of RUN3."""
    peak = RUN3["line"] * math.sqrt(2 / 3)
    part = (t - RUN3["load_from"]) / (RUN3["load_to"] - RUN3["load_from"])
    load = RUN3["load"] * min(max(part, 0.0), 1.0)
    return three_phase(M3, s, peak * math.sin(W * t), -peak * math.cos(W * t), load)


def late(t, delay, peak):
    """A sine that starts at `delay`, as the stimulus `sin` of a part file."""
    return peak * math.sin(W * (t - delay)) if t > delay else 0.0


def part_three(t, s):
    """Reference test `start_in_star` of the part file: the phases start one after the other."""
    u, v, w = (late(t, k / HZ / 3, 325.0) for k in range(3))
    return three_phase(D3, s, (2 * u - v - w) / 3, (v - w) / math.sqrt(3), 0.0)


def three_phase(m, s, v_a, v_b, load):
    p = m["pole_pairs"]
    sa, sb, ra, rb, w, _ = s
    i_sa, i_ra = currents(sa, ra, m["l_ls"] + m["l_m"], m["l_lr"] + m["l_m"], m["l_m"])
    i_sb, i_rb = currents(sb, rb, m["l_ls"] + m["l_m"], m["l_lr"] + m["l_m"], m["l_m"])
    torque = 1.5 * p * (sa * i_sb - sb * i_sa)
    return (v_a - m["r_s"] * i_sa, v_b - m["r_s"] * i_sb,
            -m["r_r"] * i_ra - p * w * rb, -m["r_r"] * i_rb + p * w * ra,
            (torque - m["friction"] * w - load) / m["inertia"], w)


def view3(t, s, m=M3):
    i_sa, i_ra = currents(s[0], s[2], m["l_ls"] + m["l_m"], m["l_lr"] + m["l_m"], m["l_m"])
    i_sb, i_rb = currents(s[1], s[3], m["l_ls"] + m["l_m"], m["l_lr"] + m["l_m"], m["l_m"])
    return dict(t=t, i_u=i_sa, i_v=-i_sa / 2 + math.sqrt(0.75) * i_sb, psi_sa=s[0], psi_sb=s[1],
                psi_ra=s[2], psi_rb=s[3], torque_el=3 * (s[0] * i_sb - s[1] * i_sa), speed=s[4],
                angle=s[5])


RUN1 = dict(volts=230.0, load=0.5, capacitor=CAP)


def one_currents(s):
    m, a = M1, M1["turns_ratio"]
    i_m, i_ra = currents(s[0], s[2], m["l_ls"] + m["l_m"], m["l_lr"] + m["l_m"], m["l_m"])
    i_a, i_rb = currents(s[1], s[3], m["l_aux"] + a * a * m["l_m"], m["l_lr"] + m["l_m"],
                         a * m["l_m"])
    return i_m, i_a, i_ra, i_rb


def one(t, s):
    """Main winding at the supply; auxiliary winding reversed, with the capacitor in series."""
    v = RUN1["volts"] * math.sqrt(2) * math.sin(W * t)
    # s[6] = voltage of the capacitor from the supply to a2; the current of a1 comes from 0 V.
    return two_windings(s, v, s[6] - v, RUN1["load"]) + (-one_currents(s)[1] / CAP,)


def part_one(t, s):
    """Reference test `start_with_two_phases` of the part file."""
    return two_windings(s, late(t, 0.0, 325.0), late(t, 0.005, 325.0), 0.0)


def two_windings(s, v_main, v_aux, load):
    m, p = M1, M1["pole_pairs"]
    i_m, i_a, i_ra, i_rb = one_currents(s)
    w = s[4]
    torque = p * (s[3] * i_ra - s[2] * i_rb)
    return (v_main - m["r_s"] * i_m, v_aux - m["r_aux"] * i_a,
            -m["r_r"] * i_ra - p * w * s[3], -m["r_r"] * i_rb + p * w * s[2],
            (torque - m["friction"] * w - load) / m["inertia"], w)


def view1(t, s):
    i_m, i_a, i_ra, i_rb = one_currents(s)
    return dict(t=t, i_main=i_m, i_aux=i_a, psi_sa=s[0], psi_sb=s[1], psi_ra=s[2], psi_rb=s[3],
                torque_el=M1["pole_pairs"] * (s[3] * i_ra - s[2] * i_rb), speed=s[4], angle=s[5])


def integrate(slope, view, states, times, h):
    fine = [view(t, s) for t, s in zip(times, rk4(slope, [0.0] * states, times, h))]
    coarse = [view(t, s) for t, s in zip(times, rk4(slope, [0.0] * states, times, 2 * h))]
    # The integration is exact far below the tolerance of the test.
    for key in fine[0]:
        largest = max(abs(x[key]) for x in fine)
        assert all(abs(x[key] - y[key]) <= 1e-5 * largest for x, y in zip(fine, coarse)), key
    return fine


def period_means(slope, view, states, start, h=2e-5):
    """Mean, smallest and largest torque and mean speed of the period after `start`."""
    times = [start + k * 2e-4 for k in range(101)]
    rows = [view(t, s) for t, s in zip(times, rk4(slope, [0.0] * states, times, h))]
    torque = [r["torque_el"] for r in rows]
    return dict(start=start, torque_mean=sum(torque[1:]) / 100, torque_min=min(torque),
                torque_max=max(torque), speed=sum(r["speed"] for r in rows[1:]) / 100)


def main():
    phase = 400 / math.sqrt(3)
    print(json.dumps(dict(
        motor3=M3, motor1=M1, sync3=W / 2, sync1=W,
        t004=circuit(M3, 0.04, phase, 3), t015=circuit(M3, 0.15, phase, 3),
        standstill=circuit(M3, 1.0, phase, 3)["torque_el"], breakdown=breakdown(M3, phase, 3),
        # R13 a: windings of the test machine at 400 V / sqrt(3), 90 degrees apart, factor 2.
        two_phase=circuit(M3, 0.04, phase, 2),
        run3=RUN3, run1=RUN1,
        transient3=integrate(three, view3, 6,
                             [0.005, 0.01, 0.033, 0.07, 0.151, 0.3, 0.405, 0.42, 0.6], 1e-5),
        transient1=integrate(one, view1, 7, [0.005, 0.012, 0.05, 0.103, 0.2, 0.311, 0.6], 1e-5),
        part3=integrate(part_three, lambda t, s: view3(t, s, D3), 6, [0.04, 0.05], 1 / 150e3),
        part1=integrate(part_one, view1, 6, [0.04, 0.05], 1e-5),
        steady1=period_means(one, view1, 7, 1.5)), indent=1))


main()
