# 177 - Progress

- State: code, tests and docs done; benchmark done, waiting for the merge.
- Next step: full run, merge.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | The check is in `lohuwika-spice` (`parts/limits.rs`), not in `lohuwika-core` | expression tapes live there; it only reads rows, so every solver has it |
| 2026-12-22 | `lohuwika test` gets `--library` and `--ratings` | without it no netlist with library parts runs there, C13 could not be checked |
| 2026-12-22 | Instance names in lower case (`x1`) | as in every other output of `run` |
| 2026-12-22 | `[[limits]]` needs `format_version = "0.2"` | as `[ratings]` of 070; an old reader must refuse it |
| 2026-12-22 | `.op`: `min_time` counts as passed | an operating point lasts |
| 2026-12-22 | LDO without enable pin: `undervoltage` counts above half of `v_out` and after 10 ms | supply ramps give no false alarm |
| 2026-12-22 | A failed run runs again to find the violations before the error | rows of a failed run are not kept; only failed runs with limits pay |

## Test changes

TC-177-1 (report versions), TC-177-2 (`--ratings off` in `regress_223.rs`), TC-177-3 (number of codes,
list of fixtures the old program does not know): [docs/TEST_CHANGES.md](../../docs/TEST_CHANGES.md).

## Benchmark

50 limits, median of 7: 2.3 % and 1.5 % with real parts, 22 % in a linear RC ladder whose step takes 0.5 us.
