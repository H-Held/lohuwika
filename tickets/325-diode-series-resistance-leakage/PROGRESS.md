# 325 - Progress

Updated: 2026-12-23 @NOW@ UTC

## State

Done. The voltage no longer depends on a small `rs`, in both solvers and with fixed steps.

## Cause

One cause for B3 and B7: rounding while the matrix is filled. A net between two blocked diodes is held by `GMIN`, 1e-12 S per
diode, so by 1.6e-10 A, not by 1.6e-7 A. The diagonal is `1 / rs + 1e-12 S`. The last bit of 1000 S is 1.1e-13 S.

| `rs` | exact system | float matrix, solved exactly with fractions | old program |
|---|---|---|---|
| 1m | -162.5817 V | -158.8964 V | -158.896 V with `--max-step 1u`, -150.46 V by default |
| 10m | -162.5817 V | -163.4386 V | -163.439 V |
| 50m | -162.5817 V | -162.8567 V | -162.857 V |
| 0.1, 1 | -162.5817 V | -162.5673 V | -162.567 V |

- **B3:** Newton converges to the right solution of the rounded matrix. The tolerance, the residual and the step control cannot see
  that. The -150.46 V come from the compiled solver: it multiplies by `1 / pivot`, one more rounding. The same elimination
  by hand gives -150.4599 V.
- **B7:** near 0 V the small conductance of the junction changes from iteration to iteration and with it the last bit of
  `1 / rs`. At -0.28 V, `rs=0.1`, Newton jumps between two solutions 0.11 mV apart, 7.7 times the tolerance, for 200 iterations.
- The guess of the ticket is right: the unknowns of 281 came only after Newton had failed for good. Here it does not fail (B3),
  or fails in a fixed step without an inductor, which had no second try (B7).

## Fix

- `leakage.rs` (new): before the run it finds groups of nodes that small resistors join and that no resistor, capacitor, switch or
  source holds. Nearly every circuit has none.
- Both solvers sum the matrix over such a group after a step. If the last bit of the largest conductance hides more than
  a tenth of `reltol` of the sum, the step is repeated with the unknowns of 281 (`basis.rs`), and the run goes on with them.
- The compiled solver knows these unknowns now too. It builds its program again and goes on at the same point.
- General solver with these unknowns: a step that fails from the extrapolated start is tried again from the last point. Without it
  `leak_diode_string.cir` of 169 stopped with `MNA singular or ill-conditioned matrix`: 1e22 S beside 1e-12 S.

## Next step

Full test run and merge.

## Decisions and assumptions

- 2026-12-23: the matrix is asked, not the result. A right run converges in the same way as a wrong one.
- 2026-12-23: limit `eps / rs > 0.1 reltol` of the holding conductance. It is a tenth of the tolerance, not a new tolerance.
- 2026-12-23: circuits without such a group keep the node voltages as unknowns and their bits.
- 2026-12-23: not in the operating point. There every node has a helper conductance of 1e-12 S to ground, which moves such nets anyway.
- 2026-12-23: the compiled solver goes on with one core after the change.

## Rejected approaches

- The other unknowns from the start in every circuit with a small resistor: changes the bits of all of them.
- A smaller `reltol`, more iterations or a second try of the fixed step: the rounded matrix stays wrong.

## Results that move

@MOVES@

## Tests

| Command | Result (summary line) |
|---|---|
@TESTS@

## Test changes

None.

## Open problems

@OPEN@
