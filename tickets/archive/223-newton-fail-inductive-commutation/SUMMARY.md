# 223 - Summary

- Result: the four netlists of the LED channel (K1 to K4) and the variants of the diagnosis run to the end. The fix is on `dev` since 160.
  New on 2026-12-30: the LED current of K1 is compared with ngspice, limit 2 %.
- Merged into: dev, in one batch (223, 245, 331, 332). Version impact: Z.
- Last complete progress: commit `555fa41d`.

## Cause (R4)

The element is the ESR of the large capacitors (C411, C412: 10 uF, 5 mOhm; C103: 470 uF, 50 mOhm), the start step is the trigger.

1. The step control judged node voltages. The node between C411 and its ESR is near 0 V, so its tolerance is `abstol` = 1e-9 V.
2. At step `h` its voltage carries the rounding of 24 V times `C/h` times the ESR: 2e-8 V at 1.5e-14 s, 2.5e-6 V at 1e-16 s. A
   shorter step makes the error larger, so the step falls to 1e-16 s and stays.
3. There Newton cannot converge either and the run stops, or it reaches the step limit.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | After a rejected step below 1e-5 of the maximum step the error estimate uses the stored quantities (capacitor voltages, inductor currents) until steps are above 1e-2 of the maximum step; same rule in both solvers | their values are exact at every step; normal steps and golden data stay |
| 2026-12-22 | K2 is compared only in `vdsmax` and `vgmax`, K3 and K4 in current and peak voltage | R3 asks only for K1 |
| 2026-12-30, Henry | 2 % for `iled` of K1 until its netlist uses the model of 221, then 1 % ([decision](../../../decisions/closed/2026-12-22-223-k1-led-current-limit.md)) | ngspice with the same level 1 model gives 1.10498 A too |

Rejected: tolerance plus estimated rounding per node (up to 1000 times too large).

## Values

| Netlist | Result | ngspice |
|---|---|---|
| K1 | `iled` 1.10498 A, `vdsmax` 24.906 V, `vgmax` 11.691 V | 1.120 A, 24.90 V, 11.69 V |
| K2 | `vdsmax` 24.800 V, `vgmax` 11.683 V | 24.83 V, 11.58 V |
| K3 | `iled_pre` 2.3774 A, `vdspk` 24.910 V | 2.377 A, 24.91 V |
| K4 | `iled_pre` 4.219 A, `vdspk` 30.965 V | 4.255 A, 30.96 V |

The old engine stopped in all four (Newton) and in the three variants. Not repeated on 2026-12-30.

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `dab85671` (batch 223, 245, 331, 332; Linux, local) | 4325 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, pass in CI), 24 ignored |
| CI 52798743711 at `dab85671` | Linux, Windows, cargo deny: success |

## Test changes

None. `pwm_80_khz` compares one more value.

## Open points

- The K1 netlist can use the model of 221 now. Then the limit goes back to 1 %. Henry measured 1.110 A in ngspice with VDMOS, 0.9 %
  from the reference: tight.
- Where the rest of the difference comes from is open.
