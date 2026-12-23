# 263 - Summary

- Result: currents of pins with many diodes or transistors are 1.8 to 3.2 times as fast, all results the same bytes.
  **The time goal of C1 is not reached**, see below.
- Merged into: `dev`
- Version impact: Z

## Measured

Median of 5 runs, whole program, release build without LTO, about 20 000 steps, diodes with `cjo` behind one pin:

| Circuit | Before | After | Without the probe |
|---|---|---|---|
| 100 diodes, `.probe i(x1.p)` | 0.474 s | 0.263 s | 0.10 s |
| 400 diodes, `.probe i(x1.p)` | 4.237 s | 1.328 s | 0.34 s |

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the numbers of the junctions of a device are found once, when the probe is added | the junctions are in the order of the devices |
| 2026-12-23 | the exponential of a diode is computed once for current and slope, before twice | same argument, same bits |
| 2026-12-23 | the goal "cost of the probe below 50 %" (C1) is given up, the time now grows with the number of diodes | R1 and C1 against R2: the rest is about 0.12 us per diode and step for exponentials and logarithms, one after the other. The solver computes them in groups with other last bits, so using its values breaks R2 (same bits). The 50 % was an estimate of cleanup 254 without a measurement. |

## Tests

- 2485 passed 0 failed 16 ignored (batch of 264 262 263 034 086)
- `junctions_are_found_by_their_device`, `limited_exp_slope_keeps_the_bits`; five circuits before and after byte for byte.

## Test changes

None, only new tests.

## Open points

- If someone needs hundreds of diodes behind a measured pin: take the values of the solver and allow other last bits.
