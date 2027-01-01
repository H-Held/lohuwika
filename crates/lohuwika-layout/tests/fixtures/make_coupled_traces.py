#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Capacitance of two parallel traces over a plane, by a method of its own (LoHuWiKa#361).

Source of coupled_traces.csv. The program uses finite differences on a grid; this script has no
grid: boundary elements with the total charge (free and polarisation) on the faces of the copper
and on the top of the dielectric, the plane as mirror image. Only the standard library.

    python3 make_coupled_traces.py > coupled_traces.csv
    python3 make_coupled_traces.py --check    # one trace against Hammerstad and Jensen, coarser mesh

Copper on the dielectric, air above, no solder mask. Lengths in mm, results in pF/m.
"""
import math
import sys

EPS0 = 8.8541878128


def cells(a, b, n):
    """n cells from a to b, small at both ends."""
    x = [a + (b - a) * (1 - math.cos(math.pi * k / n)) / 2 for k in range(n + 1)]
    return list(zip(x, x[1:]))


def log_part(u, v):
    """Integral of ln(sqrt(x^2 + v^2)) from 0 to u."""
    if u == 0:
        return 0.0
    r2 = u * u + v * v
    return 0.5 * u * math.log(r2) - u + (v * math.atan(u / v) if v else 0.0)


def potential(p, e):
    """Of the element e with charge density 1 (over eps0) and its image, at p."""
    (x0, y0), (x1, y1) = e[:2]
    total = 0.0
    for sign, mirror in ((-1, 1), (1, -1)):
        if y0 == y1:
            total += sign * (log_part(x1 - p[0], p[1] - mirror * y0) - log_part(x0 - p[0], p[1] - mirror * y0))
        else:
            lo, hi = sorted((mirror * y0, mirror * y1))
            total += sign * (log_part(hi - p[1], p[0] - x0) - log_part(lo - p[1], p[0] - x0))
    return total / (2 * math.pi)


def field_y(p, e):
    """Upward field without the element's own jump."""
    (x0, y0), (x1, y1) = e[:2]
    total = 0.0
    for sign, mirror in ((1, 1), (-1, -1)):
        if y0 == y1:
            v = p[1] - mirror * y0
            if v:
                total += sign * (math.atan((x1 - p[0]) / v) - math.atan((x0 - p[0]) / v))
        else:
            lo, hi = sorted((mirror * y0, mirror * y1))
            dx2 = (p[0] - x0) ** 2
            total += sign * 0.5 * math.log((dx2 + (p[1] - lo) ** 2) / (dx2 + (p[1] - hi) ** 2))
    return total / (2 * math.pi)


def solve(a, b):
    n = len(b)
    for k in range(n):
        p = max(range(k, n), key=lambda i: abs(a[i][k]))
        a[k], a[p], b[k], b[p] = a[p], a[k], b[p], b[k]
        row = a[k]
        for i in range(k + 1, n):
            f = a[i][k] / row[k]
            if f:
                a[i] = [x - f * y if j > k else 0.0 for j, (x, y) in enumerate(zip(a[i], row))]
                b[i] -= f * b[k]
    for k in reversed(range(n)):
        b[k] = (b[k] - sum(a[k][j] * b[j] for j in range(k + 1, n))) / a[k][k]
    return b


def capacitance(lefts, w, t, h, er, n=40):
    """Charge per length of every trace with 1 V on the first one."""
    out = []  # ends, conductor or None, permittivity at the outer side
    for k, x in enumerate(lefts):
        for a, b in cells(x, x + w, n):
            out += [((a, h), (b, h), k, er), ((a, h + t), (b, h + t), k, 1.0)]
        for a, b in cells(h, h + t, max(4, n // 2)):
            out += [((x, a), (x, b), k, 1.0), ((x + w, a), (x + w, b), k, 1.0)]
    far = 40 * h
    ends = sorted(lefts)
    for a, b in zip(ends, ends[1:]):
        out += [((p, h), (q, h), None, 0) for p, q in cells(a + w, b, n)]
    for start, way in ((ends[0], -1), (ends[-1] + w, 1)):
        x = [start + way * far * (k / (2 * n)) ** 3 for k in range(2 * n + 1)]
        out += [((min(p, q), h), (max(p, q), h), None, 0) for p, q in zip(x, x[1:])]
    a, b = [], []
    for i, e in enumerate(out):
        p = ((e[0][0] + e[1][0]) / 2, (e[0][1] + e[1][1]) / 2)
        if e[2] is None:
            row = [(1 - er) * field_y(p, f) for f in out]
            row[i] += (1 + er) / 2
        else:
            row = [potential(p, f) for f in out]
        a.append(row)
        b.append(1.0 if e[2] == 0 else 0.0)
    q = solve(a, b)
    total = [0.0] * len(lefts)
    for e, s in zip(out, q):
        if e[2] is not None:
            total[e[2]] += s * e[3] * math.hypot(e[1][0] - e[0][0], e[1][1] - e[0][1]) * EPS0
    return total


def main():
    if "--check" in sys.argv:
        print("one trace 0.2/0.2/0.035/4.5:", capacitance([0.0], 0.2, 0.035, 0.2, 4.5), "Hammerstad and Jensen: 88.9")
        print("pair, gap 0.2, coarser:", capacitance([0.0, 0.4], 0.2, 0.035, 0.2, 4.5, 28))
        return
    print("# make_coupled_traces.py: boundary elements, one plane, copper on the dielectric, air above")
    print("width_mm,gap_mm,height_mm,thickness_mm,epsilon_r,between_pf_per_m,to_plane_pf_per_m")
    for gap in (0.1, 0.2, 0.4):
        own, other = capacitance([0.0, 0.2 + gap], 0.2, 0.035, 0.2, 4.5)
        print(f"0.2,{gap},0.2,0.035,4.5,{-other:.3f},{own + other:.3f}")


main()
