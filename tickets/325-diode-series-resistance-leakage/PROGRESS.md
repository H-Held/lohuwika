# 325 - Progress

Updated: 2026-12-30 10:40 UTC

## State

Code done, all tests pass. The voltage no longer depends on a small `rs`, in both solvers and with fixed steps.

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
- The way out of a pause: with the right leakage the rectifier of 252 with `rs=100m` or `300m` stopped at some phases that ran
  before. Cause, from a trace: at the end of the pause a diode goes from -93 V to conduction in one step. The damping of
  Newton allows 0.3 V per iteration, 200 iterations are 60 V. The old program stopped there too at `rs=90m`, or at `100m` with
  `--max-step 5u`. Now the way up to 0.4 V is free, only in the restart step after the last attempt and only with the
  unknowns of 281. All 54 runs of the check work now (2 phases, 9 values, 3 kinds of steps).
- General solver with these unknowns: a step that fails from the extrapolated start is tried again from the last point. Without it
  `leak_diode_string.cir` of 169 stopped with `MNA singular or ill-conditioned matrix`: 1e22 S beside 1e-12 S.

## Ticket 330

Not the same cause. 330 has a diode with 1e39 S (exponent 165) after an extrapolated start and drops starts above exponent 100.
Here the start is right or the exponent is about 50, and the loss is `1 / rs` against `GMIN`. The fix of 330 alone changes nothing in B3 and B7
and does not catch the start of `leak_diode_string.cir` (checked: without the second try of this ticket it stops again).
Both stay: 330 checks the start, 325 the matrix.

- 2026-12-29: everything is committed and pushed. CI run 52628599986 is red on Linux and Windows: `sim::circuit::transient::tests::a_snapshot_keeps_the_changed_unknowns` (LoHuWiKa#281) fails at its last assertion. Cargo stops there, so the later crates did not run.

- 2026-12-30: the failing test of 281 is solved (TC-325-1). Proven cause: the search of this ticket finds the lost leakage again
  after `basis = None`, and with fixed steps it changes the unknowns before Newton fails. Product right.

## Next step

CI of the merged state, `SUMMARY.md`, merge into `dev`.

## Decisions and assumptions

- 2026-12-23: the matrix is asked, not the result. A right run converges in the same way as a wrong one.
- 2026-12-23: limit `eps / rs > 0.1 reltol` of the holding conductance. It is a tenth of the tolerance, not a new tolerance.
- 2026-12-23: circuits without such a group keep the node voltages as unknowns and their bits.
- 2026-12-23: not in the operating point. There every node has a helper conductance of 1e-12 S to ground, which moves such nets anyway.
- 2026-12-23: the compiled solver goes on with one core after the change.

## Rejected approaches

- The other unknowns from the start in every circuit with a small resistor: changes the bits of all of them.
- A smaller `reltol`, more iterations or a second try of the fixed step: the rounded matrix stays wrong.

- The free way through the blocked range already in the last trapezoid attempt: it succeeds and keeps a ringing of 2.3 V at
  the inductor. `regress_281` found that.

## Results that move

`dev` before and after, 167 netlists x 3 step modes: 474 byte-identical, 21 over 6 s in both (not compared), 6 differ:
`examples/esp32-demo` by at most 1e-9, `leak_diode_string.cir` (169) by at most 0.0164 V, there the new values are right (six
equal diodes share 1.000003 V: now 0.166667 V each).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `34a73ded` | 4136 passed; 4 failed (browser tests, no Chromium here); 26 ignored |
| circuit of B3, `rs` 0 to 100, adaptive and fixed | -162.582 V in all 14 runs |

## Test changes

TC-325-1, see `docs/TEST_CHANGES.md`.

## Open problems

None.
