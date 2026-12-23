# 252 - Summary

- Result: both netlists of `rd.md` run to 30 ms with default settings, also with `--max-step 1u` and
  `method=gear`. `i(l1)` is within 0.01 % of the variant with `cjo=100p`.
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/252-newton-fail-mains-rectifier/PROGRESS.md` on the ticket branch,
  last commit before the archive commit

## Cause

- The nodes between inductor and bridge have no capacitance. When the diodes stop the current,
  their voltage is only `L di/dt`: it jumps by 100 V to 300 V, at every step size.
- The trapezoid rule keeps the old `L di/dt` with changed sign, BDF2 carries it on, and the
  extrapolated start of Newton follows both. The start or the solution of the step is then far
  away, or a diode starts deep in forward conduction.
- Damping moves a junction by at most 0.3 V per iteration while one conducts: 200 iterations of the
  last attempt (169) are 60 V. A shorter step does not help, so the step control gives up at 1e-6 of
  the maximum step.

| Case | Measured in the failing step |
|---|---|
| `V2`, trapezoid (t = 11.017 ms, dt = 2.1e-11 s) | `v(b)` starts at 141 V and must reach 200.5 V: 198 of 200 iterations move by 0.3 V, the last two converge too late. `v(a)`, `v(b)`, `v(s)` move together |
| `V2`, gear (t = 21.0 ms) | start with D1 at 63 V forward, damped in all 200 iterations |
| `I1` (t = 140.8 us, dt = 2.6e-11 s) | start with D3 and D4 at 35 V forward: conductance about 1e31 S, `v(b)` and `v(p)` jump by 0.3 V up and down for ever |

`cjo=100p` stores the voltage of the nodes, 1 MOhm to ground pulls them back. So the idea of `rd.md`
(only leakage sets the level) is half of the cause: the jump comes from the integration rule.

## Fix

`Engine::forget` in `transient.rs`: where the run stopped before, the step gets one more try as a
restart step: backward Euler from the last point, without extrapolation, in both half steps. The
diodes then block at once, in 2 iterations. If it fails too, the run stops with the same line.

## Result

| Netlist | max `i(l1)` | min `i(l1)` | mean `i(l1)` |
|---|---|---|---|
| `rectifier.cir`, default | 46.4502 A | -46.4503 A | 7.26565 A |
| `rectifier.cir`, `--max-step 1u` | 46.4516 A | -46.4516 A | 7.26590 A |
| `rectifier.cir`, `method=gear` | 46.4504 A | -46.4504 A | 7.26568 A |
| `cjo=100p` | 46.4504 A | -46.4504 A | 7.26565 A |
| 1 MOhm to ground | 46.4504 A | -46.4501 A | 7.26570 A |
| own integration of `L di/dt` with the diode law (3 million steps) | 46.4515 A | -46.4515 A | 7.26588 A |

`rectifier_load.cir`: mean `v(p)` over 30 ms 204.949 V, with 1 MOhm 204.949 V, with `cjo=1n`
204.951 V; volt-seconds by hand 204.92 V over whole periods. `cjo=100p` does not end here (maximum step count, also
before), so the test uses the value by hand.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | A third try after the last attempt, not a change of the last attempt | runs that need the last attempt today keep their bits too |
| 2026-12-23 | Backward Euler in both half steps of that try | with only the first one, `--max-step 1u` and gear still fail in the second half step |
| 2026-12-23 | `--fixed-step` unchanged | not in R1; the fix there would change the error line |

## Rejected approaches

- More iterations or a larger damping limit: would change runs that work, and does not end the
  jump up and down of the `I1` case.
- A higher limit `ROUNDING_VOLTS` for `rs=10m`: a looser tolerance.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test regress_252` | `5 passed; 0 failed` |
| same with the engine before the fix | `1 passed; 4 failed`, `Newton iteration failed` (t=0.0110172482 s); the passed one is the circuit without a solution |
| `rectifier_load.cir` default, median of 3, machine busy | 2.35 s, so `speed_medium` |
| `cargo test --release --no-fail-fast -j2 -p lohuwika-core -p lohuwika-spice -p lohuwika-cli -p lohuwika-cosim`, all time classes, golden data included | 1822 passed 0 failed 10 ignored |
| output of old and new program for 130 netlists of the repository, without `regress_224`, `repro` and malformed ones (87 run to the end, 1 stopped after 20 s, 42 stop with an error) | byte-identical, error lines too |
| clippy, whole workspace, and `cargo fmt --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2750 passed 0 failed 17 ignored (batch of 252 012 278) |

## Test changes

None. New tests only.

## Not verified, open points

- `rs=10m` still stops (t = 2.092 ms, before too). Another cause: 100 S next to 1e-12 S, rounding moves
  the blocked nodes by about 4.5 V (own estimate of the solver), its limit is 0.1 mV (170).
- `--fixed-step` still stops for both netlists, as before the fix or with `source-ramp interpolation
  tolerance not reached`.
- `rectifier_load.cir` writes 78 600 rows with default settings: the trapezoid rule rings
  after a commutation and holds the step short. `v(p)` is up to 4 V above its real peak of
  323.2 V for the same reason, with 1 MOhm (ran before) up to 2.4 V. With gear 1 030 rows.
- No ngspice here, so no comparison with it.
