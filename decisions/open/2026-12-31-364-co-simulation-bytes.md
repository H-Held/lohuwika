# 364: may a co-simulation change in the last digits?

- Ticket: 364
- Asked: 2026-12-31, dennisclaude1
- Status: open

## Question

R5 wants the compiled solver for co-simulations. R7 wants the same bytes as today. Both together are not possible. Which one counts?

## Why it matters

Co-simulations run on the general solver today. The two solvers add in another order, so their results differ. Measured 2026-12-31 on
two circuits of the new benchmark, without an emulator, 20 ms:

| Circuit | Compiled | General | Difference |
|---|---|---|---|
| linear filter | 0.07 s | 0.19 s | from the first step on in the 16th digit, same number of rows |
| buck converter | 0.41 s | 0.95 s | from the first row on in the 16th digit, 118757 against 120216 rows |

On the board of the benchmark (converter and firmware, 0.1 s) the solver takes about 7 of 11 seconds. A changed last digit can also move the
time of an event that the firmware sees, by a few picoseconds.

## Options

| Option | Consequences |
|---|---|
| A: compiled solver, limits of 163 R3 | Solver part about 2 times faster. Voltages stay within 10 times the tolerance, the order of the events stays. Files of old co-simulations are not equal byte for byte any more |
| B: the general solver stays | Same bytes. Only the exchange and the general solver itself can get faster |
| C: compiled solver only with an option | Both, but the fast way must be known, and there are two ways to test |

## Recommendation

A. `.tran` runs without firmware made the same change with 163, with these limits.

## Blocked

R5 of 364.

## Can continue

R1 to R4, R6 and R8 of 364.

## Answer
