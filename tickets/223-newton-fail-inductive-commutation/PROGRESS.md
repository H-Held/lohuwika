# 223 - Progress

Updated: 2026-12-22 12:35 UTC

## State

Fix and tests done. Waits for the [decision](../../decisions/open/2026-12-22-223-k1-led-current-limit.md) on the limit of
one value (K1 `iled`, C4). The branch contains 169 and 170.

## Next step

After the answer: add `iled` of K1 to `pwm_80_khz` in `crates/lohuwika-cli/tests/regress_223.rs`, merge `dev`, full run, merge.

## Cause

The element is the ESR of the large capacitors (C411, C412: 10 uF, 5 mOhm; C103: 470 uF, 50 mOhm), with the
start step as trigger.

1. The step control judged node voltages. The node between C411 and its ESR is near 0 V, so its
   tolerance is `abstol` = 1e-9 V.
2. At step `h` its voltage carries the rounding of 24 V times `C/h` times the ESR: 2e-8 V at 1.5e-14 s,
   2.5e-6 V at 1e-16 s. A shorter step makes the error larger, so the step falls to 1e-16 s and stays.
3. There Newton cannot converge either (same rounding) and the run stops, or it reaches the step limit.

The voltage across the capacitor is exact at every step. SPICE judges the step by it.

## Decisions and assumptions

| When | What | Why |
|---|---|---|
| 2026-12-22 | After a rejected step below 1e-5 of the maximum step the error estimate uses the voltages across capacitances and junctions and the inductor currents, until steps are above 1e-2 of the maximum step | normal steps stay as they were; golden data unchanged |
| 2026-12-22 | In this state a failed Newton step gets its last attempt (170) at once | a shorter step makes the rounding worse |
| 2026-12-22 | Same rule in both solvers | otherwise the compiled solver needs millions of steps before it hands over |
| 2026-12-22 | K2 is compared only in `vdsmax` and `vgmax`, K3 and K4 in current and peak voltage | R3 asks only for K1; the small current of K2 (7.3 mA, ngspice 11.4 mA) and the reverse current of the diode depend on the part models |

## Rejected approaches

- Tolerance plus estimated rounding per node: the estimate was up to 1000 times too large for voltages.

## Checks

| Netlist | Result | ngspice | Old engine |
|---|---|---|---|
| K1 | `iled` 1.10498 A, `vdsmax` 24.906 V, `vgmax` 11.691 V | 1.120 A, 24.90 V, 11.69 V | Newton |
| K2 | `vdsmax` 24.800 V, `vgmax` 11.683 V | 24.83 V, 11.58 V | Newton |
| K3 | `iled_pre` 2.3774 A, `vdspk` 24.910 V | 2.377 A, 24.91 V | Newton, t = 4.3e-14 s |
| K4 | `iled_pre` 4.219 A, `vdspk` 30.965 V | 4.255 A, 30.96 V | Newton, t = 2.6e-14 s |

- `iled` of K1 is 1.10498 A with maximum step 0.1 ns or 0.5 ns, `reltol` 1e-3 or 1e-4, trapezoid or gear, with and without `uic`.
- Variants of K3 (no `uic`, 0.02 Ohm, no diode): run now. Old engine: Newton at t = 0, Newton at 3.5e-14 s, step limit at 4.2e-10 s.
- Time on a shared machine: K1 17 s, K2 26 s, K3 1 s, K4 2 s.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core -p lohuwika-cli --test '*'` (without the browser tests) | 863 passed; 0 failed; 10 ignored |

## Test changes

None.

## Open problems

- C4: `iled` of K1 is 1.3 % off, limit 1 %. Decision open.
- Assumption, not checked: the difference comes from the gate-drain capacitance (constant here).
