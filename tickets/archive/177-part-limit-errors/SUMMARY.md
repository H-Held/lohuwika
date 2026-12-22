# 177 - Summary

- Result: a library part declares the range in which it works (`[[limits]]`, pin keys `abs_max_*`,
  `abs_min_voltage`); a run outside of it ends with E1470 and exit code 3. Docs:
  [ratings.md](../../../docs/api/ratings.md#limits-a-part-declares),
  [SPEC 6.2](../../../library/SPEC.md#62-limits-limits).
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `6252dee`, `tickets/177-part-limit-errors/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | The check is in `lohuwika-spice` (`parts/limits.rs`), not in `lohuwika-core` | expression tapes live there; it only reads rows, so every solver has it |
| 2026-12-22 | `lohuwika test` gets `--library` and `--ratings` | without it no netlist with library parts runs there, C13 could not be checked |
| 2026-12-22 | Instance names in lower case (`x1`), test part `generic_lim_test` | as in every other output; part ids start with `generic_` |
| 2026-12-22 | `[[limits]]` needs `format_version = "0.2"` | as `[ratings]` of 070 |
| 2026-12-22 | `.op`: `min_time` counts as passed | an operating point lasts |
| 2026-12-22 | LDO `undervoltage` counts above half of `v_out` and after 10 ms | the part has no enable pin; supply ramps give no false alarm |
| 2026-12-22 | MOSFET limits are new parameters `v_ds_max` (60 V), `v_gs_max` (20 V) | a user can set them per instance |
| 2026-12-22 | A run that fails runs again to find the violations before the error | rows of a failed run are not kept; only failed runs with limits pay |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test part_limits` | 22 passed (C1 to C14, C19, C20, C22 to C25) |
| `lohuwika-libcheck check library`; `library-test library` | 0 errors, 0 warnings; 42 passed, 0 failed |
| clippy, whole workspace | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2123 passed 0 failed 16 ignored |
| state merged into `dev`: outside of `tickets/` the same files as `dev` at `27b51e4` (`git diff` empty); 251 was built on this ticket and its full run and CI tested this code | 2124 passed 0 failed 16 ignored |

Benchmark (C21), CPU time of `run --record none --threads 1`, median of 7, release build, 50 limits,
with and without `--ratings off`:

| Netlist | with | without | cost |
|---|---|---|---|
| 12 diodes, 12 MOSFETs, 7 LDOs, 271 000 steps | 1.961 s | 1.917 s | 2.3 % |
| same, LDOs at a square wave | 1.937 s | 1.909 s | 1.5 % |
| 17 resistors with limits in a linear RC ladder, 200 000 steps | 0.129 s | 0.106 s | 22 % |
| RC ladder without limits, against `dev` before (9 runs) | 0.438 s | 0.498 s | none (12 % faster, chance) |

The cost is about 0.12 to 0.16 us per step for 50 limits. Above 3 % only where a step of the solver
itself takes 0.5 us.

## Test changes

TC-177-1, TC-177-2, TC-177-3: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Not verified, open points

- R8 is not met for very small linear circuits, see the benchmark.
- Circuits that violate `abs_max_*` and ran without a message now give exit code 3, as the ticket
  asks. In the netlists of 223 the diode limit (1 A) is really exceeded; charging currents of an
  ideal step at 0 s are reported too (444 A at 5e-17 s). `--ratings warn` keeps the exit code.
- With `--cosim` or `--power`, a run that stops with an error prints no violations.
- The JUnit report has no entry for a violated limit; the exit code and the JSON report have it.
- Limits in `generic_pmos`, `generic_npn`, `generic_pnp`, `generic_zener` are still missing.
