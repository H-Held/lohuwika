#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Reference values for tests/generator.rs (LoHuWiKa#017), without the simulator.

Closed formulas and force balances for steady states, an own Runge-Kutta integration for the
vehicle, an own implicit integration for the machine with a diode bridge.
Plain Python, no packages. Write the result again with
    python3 reference.py > reference.json
"""
import json
import math

# DC motor and BLDC machine of the checks: SI units.
DC = dict(r_winding=1.2, k=0.03, friction=1e-5, inertia=1e-4)
BLDC = dict(k_e=0.05, r_phase=0.2, l_phase=100e-6, pole_pairs=4, friction=1e-5)
# Defaults of the hub part.
HUB = dict(k_e=0.6, r_motor=0.2, l_motor=200e-6, wheel=0.25, mass=100.0, c_rr=0.01, cd_a=0.5,
           rho=1.225, eta=0.97, i_q=0.02, i_max=20.0, i_regen=15.0, i_charge=8.0,
           a_brake=2.5)
G = 9.80665
BUS = 36.0


def dc():
    r, k, b = DC["r_winding"], DC["k"], DC["friction"]

    def powers(w, load):
        i = k * w / (r + load)
        p = dict(speed=w, current=i, p_el_load=load * i * i, p_loss_cu=r * i * i, p_loss_fric=b * w * w)
        p["p_shaft"] = (k * i + b * w) * w
        p["efficiency"] = p["p_el_load"] / p["p_shaft"]
        return p

    # shaft_torque = b w + k^2 w / (r + load)
    free = powers(0.05 / (b + k * k / (r + 4.0)), 4.0)
    return dict(open_voltage=k * 300.0, driven=powers(300.0, 4.0), free=free)


def diode(v):
    """Current and slope of `generic_diode`: 10 fA, 1 Ohm in series, 27 degC."""
    i_s, r, vt = 10e-15, 1.0, 1.380649e-23 * 300.15 / 1.602176634e-19
    if v <= 0:
        return i_s * (math.exp(max(v / vt, -100)) - 1), 1e-12
    lo, hi = 0.0, v
    # v = vt ln(1 + i / i_s) + r i, by bisection and Newton in i.
    i = max(v - 0.7, 1e-14)
    for _ in range(100):
        f = vt * math.log1p(i / i_s) + r * i - v
        lo, hi = (i, hi) if f < 0 else (lo, i)
        slope = vt / (i + i_s) + r
        new = i - f / slope
        if not lo <= new <= hi:
            new = (lo + hi) / 2
        if abs(new - i) <= 1e-13 * abs(new) + 1e-18:
            break
        i = new
    return i, 1 / (vt / (i + i_s) + r)


def solve(a, b):
    """Gaussian elimination with pivoting."""
    n = len(b)
    a = [row[:] + [x] for row, x in zip(a, b)]
    for c in range(n):
        p = max(range(c, n), key=lambda r: abs(a[r][c]))
        a[c], a[p] = a[p], a[c]
        for r in range(c + 1, n):
            f = a[r][c] / a[c][c]
            for k in range(c, n + 1):
                a[r][k] -= f * a[c][k]
    x = [0.0] * n
    for r in reversed(range(n)):
        x[r] = (a[r][n] - sum(a[r][k] * x[k] for k in range(r + 1, n))) / a[r][r]
    return x


def bridge(points, w=400.0, load=10.0, periods=4):
    """Machine at the speed w, six diodes, a resistor; means over the last electrical period.
    Backward Euler; unknowns: three terminals, positive output, star point. The negative output is 0 V."""
    m = BLDC
    period = 2 * math.pi / (w * m["pole_pairs"])
    h, lh = period / points, m["l_phase"] * points / period
    gx = 1 / (m["r_phase"] + lh)
    i, x = [0.0] * 3, [15.0, 15.0, 15.0, 30.0, 15.0]
    out = dict(v_dc=0.0, p_load=0.0, p_loss_cu=0.0, p_diode=0.0, torque=0.0)
    for k in range(1, periods * points + 1):
        shape = [math.sin(2 * math.pi * k / points - n * 2 * math.pi / 3) for n in range(3)]
        e = [m["k_e"] * w * s for s in shape]
        for _ in range(200):
            f, j = [0.0] * 5, [[0.0] * 5 for _ in range(5)]
            top, low = [], []
            for n in range(3):
                now = gx * (x[n] - x[4] - e[n] + lh * i[n])
                (it, gt), (ib, gb) = diode(x[n] - x[3]), diode(-x[n])
                top.append(it)
                low.append(ib)
                f[n] = now + it - ib
                j[n][n] += gx + gt + gb
                j[n][3] -= gt
                j[n][4] -= gx
                f[4] += now
                j[4][n] += gx
                j[4][4] -= gx
                f[3] += it
                j[3][n] += gt
                j[3][3] -= gt
            f[3] -= x[3] / load
            j[3][3] -= 1 / load
            d = solve(j, [-v for v in f])
            big = max(abs(v) for v in d)
            x = [a + b * min(1.0, 2.0 / big if big else 1.0) for a, b in zip(x, d)]
            if big < 1e-10:
                break
        else:
            raise ArithmeticError("no convergence")
        i = [gx * (x[n] - x[4] - e[n] + lh * i[n]) for n in range(3)]
        if k > (periods - 1) * points:
            v = x[3]
            out["v_dc"] += v / points
            out["p_load"] += v * v / load / points
            out["p_loss_cu"] += m["r_phase"] * sum(c * c for c in i) / points
            out["p_diode"] += sum(a * (x[n] - v) + b * -x[n]
                                  for n, (a, b) in enumerate(zip(top, low))) / points
            out["torque"] -= m["k_e"] * sum(a * b for a, b in zip(shape, i)) / points
    out["p_loss_fric"] = m["friction"] * w * w
    out["p_shaft"] = out["torque"] * w + out["p_loss_fric"]
    return out


def slope_angle(grade):
    return math.atan(grade / 100)


def resistance(v, grade, m):
    a = slope_angle(grade)
    return (m["c_rr"] * m["mass"] * G * math.cos(a) + 0.5 * m["rho"] * m["cd_a"] * v * v
            + m["mass"] * G * math.sin(a))


def steady(throttle, grade=0.0, wheel=0.25):
    """Speed at which the motor carries all driving resistances, by bisection."""
    m = dict(HUB, wheel=wheel)
    r = wheel / 2

    def force(v):
        i = min((throttle * BUS - m["k_e"] * v / r) / m["r_motor"], m["i_max"])
        return m["k_e"] * i / r - resistance(v, grade, m)

    lo, hi = 0.0, 100.0
    assert force(lo) > 0 > force(hi)
    for _ in range(200):
        mid = (lo + hi) / 2
        lo, hi = (mid, hi) if force(mid) > 0 else (lo, mid)
    i = min((throttle * BUS - m["k_e"] * lo / r) / m["r_motor"], m["i_max"])
    return dict(speed_ms=lo, speed_kmh=3.6 * lo, i_motor=i)


def runge_kutta(slope, s, h):
    step = lambda f, d: [a + f * b for a, b in zip(s, d)]
    a = slope(s)
    b = slope(step(h / 2, a))
    c = slope(step(h / 2, b))
    d = slope(step(h, c))
    return [x + h / 6 * (p + 2 * q + 2 * u + w) for x, p, q, u, w in zip(s, a, b, c, d)]


def coast(v_kmh, times, h=0.01):
    """Only rolling resistance and drag, against the closed solution
    v = v_1 tan(atan(v_0 / v_1) - t F_roll / (m v_1)), v_1 = speed at which both are equal."""
    m, s, out = HUB, [v_kmh / 3.6], []
    roll, drag = m["c_rr"] * m["mass"] * G, 0.5 * m["rho"] * m["cd_a"]
    v1 = math.sqrt(roll / drag)
    for k in range(round(times[-1] / h) + 1):
        for t in times:
            if abs(k * h - t) < h / 2:
                exact = v1 * math.tan(math.atan(v_kmh / 3.6 / v1) - t * roll / m["mass"] / v1)
                assert abs(exact - s[0]) < 1e-9, (exact, s[0])
                out.append(dict(t=t, speed_kmh=3.6 * exact))
        s = runge_kutta(lambda s: [-resistance(s[0], 0.0, m) / m["mass"]], s, h)
    stop = math.atan(v_kmh / 3.6 / v1) * m["mass"] * v1 / roll
    assert times[-1] < stop
    return dict(points=out, stop=stop)


def regen_current(emf, wanted, m):
    """Largest current that keeps the limits of motor and battery at the bus BUS."""
    power = (m["i_charge"] + m["i_q"]) * BUS / m["eta"]
    most = min(wanted, m["i_regen"], 0.4 * emf / m["r_motor"])
    if (emf - m["r_motor"] * most) * most <= power:
        return most
    lo, hi = 0.0, most
    for _ in range(60):
        mid = (lo + hi) / 2
        lo, hi = (mid, hi) if (emf - m["r_motor"] * mid) * mid <= power else (lo, mid)
    return lo


def brake(v_kmh, end_kmh, h=1e-3):
    """Brake 1 at a stiff bus until end_kmh. The current reaches its limit at once: l / r is 1 ms.
    State: speed, energy into the bus, copper, converter, mechanical brake in J."""
    m = HUB
    r = m["wheel"] / 2
    force = m["a_brake"] * m["mass"]

    def slope(s):
        emf = m["k_e"] * s[0] / r
        i = regen_current(emf, force * r / m["k_e"], m)
        out = (emf - m["r_motor"] * i) * i
        mech = force - m["k_e"] * i / r
        return [-(force + resistance(s[0], 0.0, m)) / m["mass"], m["eta"] * out - m["i_q"] * BUS,
                m["r_motor"] * i * i, (1 - m["eta"]) * out, mech * s[0]]

    s, t = [v_kmh / 3.6, 0.0, 0.0, 0.0, 0.0], 0.0
    while True:
        new = runge_kutta(slope, s, h)
        if new[0] <= end_kmh / 3.6:
            f = (s[0] - end_kmh / 3.6) / (s[0] - new[0])
            s, t = [a + f * (b - a) for a, b in zip(s, new)], t + f * h
            break
        s, t = new, t + h
    emf = m["k_e"] * v_kmh / 3.6 / r
    return dict(time=t, e_regen_j=s[1], e_cu_j=s[2], e_conv_j=s[3], e_brake_mech_j=s[4],
                i_motor_start=-regen_current(emf, force * r / m["k_e"], m))


def main():
    fine, coarse = bridge(4000), bridge(2000)
    for k in fine:
        assert abs(fine[k] - coarse[k]) <= 2e-3 * abs(fine[k]), (k, fine[k], coarse[k])
    parts = sum(fine[k] for k in ("p_load", "p_loss_cu", "p_diode", "p_loss_fric"))
    assert abs(parts - fine["p_shaft"]) < 2e-3 * parts, (parts, fine["p_shaft"])
    a, b = brake(20.0, 5.0), brake(20.0, 5.0, 2e-3)
    assert all(abs(a[k] - b[k]) <= 1e-4 * abs(a[k]) for k in a), (a, b)
    emf = BLDC["k_e"] * 400.0
    print(json.dumps(dict(
        dc=dc(),
        bldc=dict(phase_peak=emf, line_peak=math.sqrt(3) * emf, bridge=fine),
        hub=dict(params=HUB, bus=BUS, throttle_half=steady(0.5), grade_5=steady(0.3, 5.0),
                 wheel_040=steady(0.5, wheel=0.4), coast_20=coast(20.0, [5.0, 10.0, 20.0, 30.0, 40.0]),
                 brake_20=a)), indent=1))


main()
