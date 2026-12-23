# 255 - Summary

- Result: the memory of a written result is free before the next run may start. `Room::written` takes the result and drops it first, so the order cannot be wrong again.
- Merged into: `dev`
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | kept the limit of `c1_c5_the_budget_limits_the_runs_at_once` (64 MiB) | the program was wrong, not the test |

## Tests

- 2222 passed 0 failed 16 ignored (batch of 255 256 257)
- `a_result_is_gone_before_its_place_is_free` fails with the old order (held bytes 0 instead of 70).
- Peak memory of the netlist of `c1_c5`, 7 programs at once on 8 cores: before 372 runs, 95 % below 55.2 MB, 7 above 58 MB, most 61.9 MB; after 405 runs, 95 % below 52.1 MB, none above 58 MB, most 56.4 MB. Limit of the test: 67.1 MB.

## Test changes

None, only new tests.

## Open points

- One full run on 2026-12-23 failed with 71.0 MB; this is the likely reason, also for a red Linux run in the CI whose log was not readable.
