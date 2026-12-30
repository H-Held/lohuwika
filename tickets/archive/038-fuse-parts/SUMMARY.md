# 038 - Summary

- Result: 16 fuse parts (blade, 5x20 mm, 6.3x32 mm, SMD; fast and slow) with rated currents, time-current curve, heat, ambient temperature and blowing. Library table `[fuse]`, errors E0920 to E0922, `lohuwika-libcheck list` and `check --datasheet-points`.
- Merged into: dev. Version impact: Y.
- Last complete progress: `tickets/038-fuse-parts/PROGRESS.md` at commit `7c85d05f`.

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | A fuse is a library part with signals and a state machine, no new device in the core: every analysis and option of parts works with it |
| 2026-12-30 | One row of `[[fuse.ratings]]` per rated current sets `r_cold`, `c_th`, `r_th` of the instance. `[fuse]` is an additive table of format 0.2 |
| 2026-12-30 | One thermal time constant. It meets every window of every family. Times between the points are estimates (docs) |
| 2026-12-30 | Limits: ISO 8820-3, IEC 60127-2 and UL 248-14 as quoted in public datasheets. The standards were not bought. Micro2, SMD and own limits have `assumed = true`. Resistances are an own power law, `r_th` and `c_th` an own fit |
| 2026-12-30 | R6: no command listed parts, so `lohuwika-libcheck list` is new |
| 2026-12-30 | R4: `.stim ... pwl` reads the table of `lohuwika layout thermal --csv` (`T(<REF.PAD>)`) |
| 2026-12-30 | R7: the fit is for the default rating; E0921 when the best fit misses a point by more than a factor of 2 (assumed) |
| 2026-12-30 | The netlists of the checks are in `lohuwika-cli/tests/fuse.rs`, not in `lohuwika-core/tests/fixtures`: the core does not know library parts |

## Rejected approaches

- Device in `lohuwika-core`: a second way for ambient, results, state and netlist, no gain.

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `7c85d05f` (Linux, local) | 4175 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52764025059 at `7c85d05f` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| C1, C4, C12 to C14: `libcheck/fuse`; C2, C3, C5 to C11: `cli/fuse` | pass |
| `lohuwika library-test library` | 163 passed, 0 failed |

C3 runs the smallest, the default and the largest rating at every curve point in the engine. libcheck checks all ratings with
the closed solution; both agree within 2 %.

## Test changes

TC-038-1 (80 to 83 codes), TC-038-2 (`every_code_has_negative_test` also reads `tests/fixtures/fuse`). Without the E0921
fixture the test names E0921 (seen).

## Not verified, open points

- No comparison with a measured fuse. The values are the middle of a family, not a product.
- A fuse with its overload already in the operating point blows at 0 s (docs). `.op`, `.dc`, `.ac` do not blow fuses.
- The board tool does not get the loss of the fuse from the simulation: `[[heat_source]]` by hand (docs).
