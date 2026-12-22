# 223: limit for the LED current of K1

- Date: 2026-12-22
- Ticket: 223
- Asked by: AI of Dennis Pockrandt

## Question

May the LED current of K1 differ from ngspice by up to 2 % instead of 1 %?

1. Yes, 2 % for this one value until 221 (power MOSFET model) is done, then 1 % again. 223 can merge now.
2. No, 1 % stays. 223 waits for 221, which itself needs 223 and 216. The runs keep stopping on `dev`.
3. Drop the comparison of this value. 223 can merge, the difference is checked by no test.

Recommendation: 1.

## Background

- Measured: 1.1050 A, ngspice 1.120 A, difference 1.3 %. The other two values of K1 are inside 1 % (24.906 V, 11.691 V).
- The solver is not the cause: maximum step 0.1 ns or 0.5 ns, `reltol` 1e-3 or 1e-4, trapezoid or gear, with and without `uic` all give 1.10498 A.
- Without switching the currents agree: K3 2.3774 A, ngspice 2.377 A. K4 4.219 A, ngspice 4.255 A (0.9 %).
- Assumption, not checked: the part library has a constant gate-drain capacitance, the ngspice netlist another MOSFET model. 1.3 % is about 80 ns more on-time per period.

## Blocked

The merge of 223 (check C4). The fix is finished on `ticket/223-newton-commutation`.

## Continues

Everything else.
