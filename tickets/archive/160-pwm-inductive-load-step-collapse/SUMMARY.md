# 160 - Summary

- Result: both netlists run to 384 us with default tolerances, all values within 0.2 % of ngspice.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `8cd23ce`, `tickets/160-pwm-inductive-load-step-collapse/PROGRESS.md`

| Netlist, mode | vdmax | ilk | idmax | idavg | time |
|---|---|---|---|---|---|
| ngspice 44.2 | 25.005 V | 2.1824 A | 2.1454 A | 68.47 mA | - |
| `led_line_clamp`, adaptive | 25.0044 V | 2.1823 A | 2.1453 A | 68.46 mA | 1.2 s |
| `led_line_clamp`, `--fixed-step` | 25.0043 V | 2.1813 A | 2.1433 A | 68.35 mA | 1.7 s |
| ngspice 44.2 | 175.25 V | 2.2551 A | - | - | - |
| `led_line_no_clamp`, adaptive | 175.22 V | 2.2551 A | - | - | 0.1 s |

## Cause

The LED strip lies between two inductors. Its nodes `b` and `n2` have a capacitance between them
and none to ground, so their voltage to ground is only `L di/dt`. At small steps that is the
rounding of a current times `L / h`. The trapezoid rule also keeps an error there and changes its
sign at every step. The step control took both for a local error and cut the step, which made
them larger.

| Measurement | Before | After |
|---|---|---|
| Difference of `v(n2)` between one step and two half steps, at 1.2 ps, 0.6 ps, 0.3 ps | 0.3 mV, 1 mV, 4.6 mV: a real local error would fall | same, no longer used below 1 % of the maximum step |
| `v(b)` at steps of 10 ps to 160 ps, sign changes at every step (rule of 223, without the Euler step) | 6.7 kV | gone after one Euler step |
| Rows of `led_line_no_clamp` up to 45.841 us | 92 825 | 5 534 |

`--fixed-step`, `idmax` 2.52 A: the clamp diode turned on within one step of 10 ns, then the
current of its capacitance changed sign at every step.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | Built on 223, its engine part lands here | 160 needs its rule for small steps. 223 stays open only for the limit of one value ([decision](../../../decisions/closed/2026-12-22-223-k1-led-current-limit.md)); its tests of today are included and pass |
| 2026-12-22 | Nodes that only inductors join to ground do not limit a step below 1 % of the maximum step, if all other nodes meet the tolerance | Capacitor voltages and inductor currents are still checked, so no step misses the tolerance of a stored quantity |
| 2026-12-22 | One backward Euler step on leaving the small steps, only in circuits with such nodes | Clears the ringing. For all circuits it changed the golden case `models_time_breakpoint_without` |
| 2026-12-22 | Fixed steps: finer steps where a diode turns on and a capacitor current would ring | Same way as for B sources (119) and switches (137) |
| 2026-12-22 | Rounding rule of 170 also with 200 Newton iterations set | `--fixed-step` always sets 200, so it never got that attempt |
| 2026-12-22 | Floor of the voltage error of 224: 2e-11 V, was 1e-11 V | 2e-11 V is the noise measured in 224. See the open point on `kcl_mos_switch` |

## Rejected

- Refinement of the linear solution in the last Newton attempt: two tests of 223 failed.
- No voltage floor at all: 224 runs, but up to 84 s (limit 60 s), with the floor 5 s to 18 s.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --test regress_160` | `6 passed; 0 failed` |
| both netlists on `dev` before 224 and 223 | `maximum step count 1000000 exceeded at t = ` (C4) |
| core, spice and cli, all time classes | 1342 passed, 0 failed, 10 ignored |
| golden data | unchanged, 73 of 73 cases, max relative error 0 |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 1933 passed 0 failed 16 ignored |

## Test changes

None.

## Not verified, open points

- `kcl_mos_switch` (211) depends on the step pattern: its limit is as small as the rounding
  (residual 1.1e-14 A at a limit of 0.98e-14 A with a floor of 1e-11 V; passes with 1e-13, 3e-12,
  5e-12 and 2e-11 V). Any change of the steps can make it fail. Belongs to the
  [decision of 245](../../../decisions/closed/2026-12-22-245-kcl-limit.md).
- `led_line_no_clamp` with `--fixed-step` still stops: `source-ramp interpolation tolerance not
  reached`. Not required here.
- `smps_l1` and `smps_l2` with tight tolerances (Findings) not run again.
