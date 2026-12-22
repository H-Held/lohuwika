# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Closed solutions of the 4 golden cases of TC-137-1 (LoHuWiKa#214).

Run from this folder: python3 crosscheck.py > crosscheck.txt
Standard library only. Uses only the circuit values of the cases, never a simulator result.
Formulas and tolerances: README.md. Exact rational arithmetic, rounded once.
"""

from fractions import Fraction as F


def f(x):
    return repr(float(x))


def case(name, step, method):
    print(f"\ncase {name} {f(step)} {method}")


def phase(node, start, y_inf, y_start=None, tau=F(0)):
    """`phase <node> <start> <y_inf> <k> <tau>`: y = y_inf + k exp(-(t - start) / tau)."""
    k = F(0) if y_start is None else y_start - y_inf
    print(f"phase {node} {f(start)} {f(y_inf)} {f(k)} {f(tau)}")


US, NS = F(1, 10**6), F(1, 10**9)

print("# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause")
print("# LoHuWiKa#214: written by crosscheck.py, do not edit. Format and formulas: README.md.")
print("limit abs_v 1e-09")
print("limit event_steps 1")
print("limit skip_steps 2")
print("limit wrong_factor 1.001")

# 10 V, 1 kOhm, switch to ground (1 Ohm / 1 MOhm, threshold 2.5 V +- 0.5 V). Control 0 to 5 V
# in 100 us, back to 0 V at 200 us.
case("models_switch", F(1, 10**7), "trap")
v, r, ron, roff = F(10), F(1000), F(1), F(10**6)
closed, opened = v * ron / (r + ron), v * roff / (r + roff)
on = F(3) / 5 * 100 * US
off = 100 * US + (5 - F(2)) / 5 * 100 * US
phase("OUT", F(0), opened)
phase("OUT", on, closed)
phase("OUT", off, opened)

# 1 V, switch (1 mOhm / 1 GOhm, threshold 0.5137 V) into 1 kOhm. Control 0 to 1 V in 1 ms.
case("models_switch_timing_fixed", F(1, 10**5), "trap")
r, ron, roff = F(1000), F(1, 1000), F(10**9)
phase("o", F(0), r / (r + roff))
phase("o", F(5137, 10000) / 1000, r / (r + ron))

# Gate driver: 12 V, 7 Ohm up and down, threshold 1.6 V, delay 20 ns on, 40 ns off. Input
# pulse 0 to 3.3 V, delay 1 us, edges 1 ns, 5 us high.
vdd, rd = F(12), F(7)
on = 1 * US + F(16, 33) * NS + 20 * NS
off = 1 * US + 1 * NS + 5 * US + (1 - F(16, 33)) * NS + 40 * NS

case("models_gate_driver_load", NS, "be")  # 7 Ohm load
phase("OUT", F(0), F(0))
phase("OUT", on, vdd * 7 / (rd + 7))
phase("OUT", off, F(0))

case("models_gate_driver_gate", NS, "be")  # 15 Ohm and 2 nF
rg, tau = F(15), (rd + 15) * 2 * NS
share = rd / (rd + rg)  # part of v(G) - target that is left at OUT
phase("G", F(0), F(0))
phase("G", on, vdd, F(0), tau)
phase("G", off, F(0), vdd, tau)
phase("OUT", F(0), F(0))
phase("OUT", on, vdd, vdd - vdd * share, tau)
phase("OUT", off, F(0), vdd * share, tau)
