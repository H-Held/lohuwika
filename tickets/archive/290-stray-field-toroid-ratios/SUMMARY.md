# 290 - Summary

- Result: with the parts and the geometry of the source `lohuwika layout stray` gives 64 for drum against toroid (source 79.5, allowed
  40 to 160) and 14.4 for the return wire outside against on top (source 24, must be above 10).
- Merged into: dev. Version impact: Y (optional key `winding_return_radius` of `[inductor]`).
- Last complete progress: commit `4e0fea69`.

## What changed

- Part format: `winding_return_radius`, only for `toroid`, positive, needs `winding_return` and `stray_dipole`
  ([SPEC](../../../library/SPEC.md)).
- With the key the winding and its return wire are two round turns with opposite currents. Without it all voltages are as before.
- Docs: [layout.md](../../../docs/api/layout.md), section "Model".

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-30, Henry | A: parts, sizes, distance and radii of the source ([decision](../../../decisions/closed/2026-12-23-290-toroid-ratios.md)) | the ratios belong to these parts |
| 2026-12-30 | the radius of the turn around the ring follows from `stray_dipole` | it is the area of one turn, so one new key is enough |
| 2026-12-30 | round turns, not dipoles, when the key is there | 3.6 mm from the middle a turn of 2.46 mm is no dipole; dipoles give 10.7 |
| 2026-12-30 | both turns at half height | the source gives no height. With equal heights the wire on top gives 0.0044 nH, as in the source |
| 2026-12-30 | `library/parts` stays; the small drum has the dipole of the library drum | generic values, not those of the two 4.7 uH parts; the same value as in Henry's check |

No constant was set to reach a ratio (R2).

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `4e0fea69` (Linux, local) | 4330 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, pass in CI), 24 ignored |
| CI 52801594825 at `4e0fea69` | Linux, Windows, cargo deny: success |

New: `layout/stray::t290_*` (3), `libcheck/winding_return` (2). The voltages are compared with an integral of the test's own.

## Test changes

None. Only comments of C1 and C21 of 110 name the new tests.

## Open points

- The source is a simulation. Nothing is measured.
- The height of the return wire is an assumption. With the wire on top 0.9 mm higher the ratio is 46 (long side along the track) or
  6 (short side).
