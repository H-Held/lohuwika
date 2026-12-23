# 281 - Summary

- Result: both netlists of 252 run to 30 ms with `rs=10m`, with `--fixed-step` and with both, `trap` and `gear`.
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/281-newton-fail-rectifier-rs/PROGRESS.md` on the ticket branch, the commit
  before the archive commit

## Cause

| Case | Cause | Evidence |
|---|---|---|
| `rs=10m` | The diagonal of the inner diode node is `100 S + 1e-12 S`. The last bit of 100 S is 1.4e-14 S, so about 1 % of the leakage is lost while the matrix is filled. No solver and no refinement gets it back. Only leakage holds the nodes of a blocked bridge, so they move by volts | Unit test: 200 V over 1e-12 S and 3e-12 S with 10 mOhm between them gives 50.08 V instead of 50 V; with the other unknowns 50 V within 1e-9 V |
| `--fixed-step`, stop | A fixed step had no second try. The voltage `L di/dt` jumps when diodes stop the current, at any step size: Newton does not arrive, or the check of the source ramp never passes | both error lines occur, which one depends on phase and `rs` |
| `--fixed-step`, wrong value | The trapezoid rule keeps the last `L di/dt` with changed sign at every step. After two half steps the sign is back, so the error estimate does not see it | first version: mean `v(p)` 185.9 V instead of 204.9 V |

## Fix

- `basis.rs`: where the run stopped, the rest of it uses the voltages across the resistors as unknowns, not the node
  voltages. The equation of a node is the sum over the nodes behind its resistors, so 100 S cancels before it is
  rounded. Same equations, same tolerances.
- `transient.rs`: a fixed step where Newton fails (only in circuits with an inductor), or where a node joined to an
  inductor misses the ramp check, is redone with adaptive steps (the way of 119 and 160), all backward Euler, until a
  full step meets the tolerance. The next fixed step is backward Euler too. If the adaptive steps fail, the run stops with the old line.

## Result

Reference: `rectifier.cir` of 252 with default settings, 46.4501 A, -46.4503 A, mean 7.26565 A; `rectifier_load.cir`
by hand, mean `v(p)` 204.92 V, with `rs=10m` 204.72 V.

| Netlist (`trap`) | max `i(l1)` | min `i(l1)` | mean `i(l1)` | mean `v(p)` |
|---|---|---|---|---|
| `rectifier`, `rs=10m` | 46.1853 A | -46.1851 A | 7.22507 A | - |
| `rectifier`, `--fixed-step` | 46.450 A | -46.451 A | 7.2656 A | - |
| `rectifier`, both | 46.215 A | -46.186 A | 7.2326 A | - |
| `rectifier_load`, `rs=10m` (ran before) | 10 A | -10 A | - | 204.730 V |
| `rectifier_load`, `--fixed-step` | 10 A | -10 A | - | 204.914 V |
| `rectifier_load`, both | 10 A | -10 A | - | 204.717 V |

Sweep: 232 runs. Both netlists; `rs` 0, 1 uOhm to 10 Ohm (12 values); phase of the mains 0 to 271 degrees (8 values);
maximum step 1 us to 100 us (6 values); `trap` and `gear`; adaptive and fixed. Of the 152 runs over `rs` and phase, 100
stopped before the change. Now 227 of 232 end, 5 do not (see open points). Not every combination was run.

Other netlists of the repository that stopped with `--fixed-step` and run now: `regress_160/led_line_no_clamp`
(`vdmax` 173.76 V, `ilk` 2.2487 A; ngspice 175.25 V, 2.2551 A), `regress_170/short_no_trip`,
`regress_252/rectifier_cjo`. The values of the last two were not checked.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | Other unknowns only after all tries of 169, 170 and 252 failed | runs that work today keep their bits |
| 2026-12-23 | From then on for the rest of the run | the same nodes fail again in every blocked phase |
| 2026-12-23 | All resistors take part, the smallest first, no limit in Ohm | no free number; the way also holds for wiring resistances |
| 2026-12-23 | The ramp check gives way only at nodes joined to an inductor | a source that no step resolves still stops (test `c4_unresolvable_ramp_still_fails`) |
| 2026-12-23 | Second try of a fixed step after a Newton failure only with an inductor in the circuit | that is the cause found here; the test `newton_failure_is_reported_at_the_minimum_step` (diode and resistor, 2 iterations) asks for the error |
| 2026-12-23 | A fixed run that fails for good shows the line of the fixed step, without time | R4, edge case of `rd.md` |

## Rejected approaches

- A higher limit `ROUNDING_VOLTS`: a looser tolerance.
- Iterative refinement: the leakage is lost before the solver sees the matrix.
- Other unknowns from the start: would change the bits of every run with a small resistor.
- Adaptive trapezoid steps after a failed fixed step: wrong `v(p)` (see Cause). With one backward Euler step at the start,
  3 of 232 points of the sweep did not end within 60 s.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test regress_281` | 7 passed; 0 failed |
| both netlists with the program before the fix, `rs=10m` and `--fixed-step` | `Newton iteration failed` or `source-ramp interpolation tolerance not reached`; only `rectifier_load` with `rs=10m` and adaptive steps ran |
| `cargo test --release --no-fail-fast -p lohuwika-core -p lohuwika-spice -p lohuwika-cosim -p lohuwika-cli -- --skip speed_medium --skip speed_slow`, golden data and tests of 169, 170, 224, 252 included | 2045 passed; 0 failed; 6 ignored |
| output of old and new program, 152 netlists of the repository, each default, `--fixed-step`, `--max-step 1u` | byte-identical wherever the old run ended without error within the time limit; error lines identical, except the fixed runs that work now |
| cost, user instructions (perf counter), old and new: `osc_l3_phase_shift_line --fixed-step`, `rectifier_load` | 50.2e9 and 50.7e9, 11.8e9 and 11.95e9: about 1 % more. Times were too noisy (busy machine): `osc_l1_ring_lc --fixed-step`, median of 7, 21.0 s and 20.9 s |
| `cargo test --release -p lohuwika-cli`, all time classes of `regress_160`, `regress_223`, `regress_224`, `regress_252`, `short_on_line`, `newton_last_attempt` | 26 passed; 0 failed |
| clippy, whole workspace, and `cargo fmt --check` | clean |
| full local run after the merge of `dev` | 3264 passed 0 failed 17 ignored (batch of 281 298 013 173 304) |

## Test changes

None in expected values. The unit test `spread_finds_the_common_error_of_two_joined_nodes` passes one more argument (`None`),
because the private function `spread` got one. It is no change of a limit, so it has no TC number.

## Not verified, open points

- `rectifier_load` with `rs` of 1, 20 and 30 uOhm still stops, as before, with another error: `MNA voltage-source constraint
  violated`. 10 uOhm and 50 uOhm run. Assumed cause: damping makes the update so small that it counts as converged.
- `rectifier` with `rs=30m`, `gear` and `--fixed-step` needs about 50 s; the adaptive run 5 s to 16 s. It stays at steps of
  1e-11 s near 2.107 ms, where the last attempt still works now and then, so the other unknowns come late. Using them
  earlier would change runs that work today.
- Fixed steps without an inductor get no second try. Trial: `steady/astable`, `timer_s1`, `timer_s2` and `opamp_s1` of the
  benchmark set, which stop with `--fixed-step`, ran with one. That needs its own ticket.
- `timer_l2_pwm_four_phase_buck` with `--fixed-step` stopped after 0.1 s and now goes on for minutes: 100 000 steps
  reach 52 us of 250 us, its end was not reached.
- With `rs=10m` and `--fixed-step` the largest current is 0.06 % and the mean 0.1 % off the adaptive run: backward Euler is
  of first order.
- 22 `--fixed-step` runs and up to 11 others of the benchmark set took longer than the limit of 25 s with the old program;
  9 of them were compared with a longer limit and are identical, the rest was not compared.
- The sweep and those 9 ran before the last refactoring of the stamps (for speed). After it, 6 rectifier runs gave the same
  bytes, and all tests and the comparison of the 152 netlists ran again.
- `speed_medium` and `speed_slow` tests: only those of `regress_160`, `223`, `224`, `252` and `short_on_line` were run.
- No ngspice here, so no new comparison with it.
