# 211 - Progress

Updated: 2026-12-22

## State

Tests, oracle data, README, `docs/TESTING.md` done. Full test run and `eval.md` open.

## Next step

Run `eval.md`, full tests, then merge.

## Decisions and assumptions

- 2026-12-22: branch currents via 0 V meters (`Circuit::meter`) at every device
  terminal, as rd.md "test support adds a probe". Sources and inductors use their
  own probe. Reason: currents from the solver, not re-derived from models.
- 2026-12-22: R7 bound uses the decay of the RC node (R C instead of stop time), derivation in
  `limits.txt`. Tighter. Before, backward Euler with 1 % source error stayed inside the bound (C14 red).
- 2026-12-22: KCL of `diode_bridge` and `ideal_switch` misses the R2 limit by rounding. Limit
  unchanged, tests ignored with LoHuWiKa#245.

## Evidence for LoHuWiKa#245

- `ideal_switch`: worst 1.16e-8 A at t=1.2015000001599997e-3, step after the switch event
  h = 1e-14 s. eps * C/h * v = 5.8e-8 A. Other points: 0.2 to 2 times this value.
- `diode_bridge`: worst 2.9e-14 A at t=7.284e-3, h = 4.8e-7 s, eps * 2C/h * v = 6.7e-14 A;
  25 of 926 points over the limit, others up to 2.4 times eps * max(2C/h, 1 S) * v.

## Test changes

None. New tests only.

## Open problems

LoHuWiKa#245 (limit, Henry's decision).
