# 267 - Progress

Updated: 2026-12-23 03:55 UTC

## State

Code, tests and docs are ready. The full run is open.

## Next step

Full run, review, merge.

## Decisions and assumptions

- 2026-12-23: a passed run tells the budget the most bytes of rows it held, not 0. So the next run waits for room. After
  its end a passed run holds nothing.
- 2026-12-23: the table of `on-fail` gets `--max-ram` too. Above the budget its rows go to the temporary file, as with
  `--record all`. This keeps the budget also when a later run is larger than the runs before.
- 2026-12-23: `pre-post` tells the size of a run that fails, `x + y + 1` rows or the whole run, with the list of each
  row. The next run may fail.
- 2026-12-23: a run above the whole budget goes alone and never waits, because no other result is open. The notice
  `notice: --jobs 1 because of --max-ram` now also comes with `on-fail`, as with `all`.
- 2026-12-23: `auto` stays: the first run reserves 4 MiB before it starts.

## Rejected approaches

- Always reserve 4 MiB: short runs would wait without need.
- Let a run wait in the middle for more room: runs could wait for each other.
- Drop the rows of a run early when the budget is full: the notice of the repeated run would depend on `--jobs`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --lib` | 92 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test record_on_fail` | 10 passed; 0 failed |
| the same without the fix | 5 new tests FAILED, as wanted: 4 in `step_cmd`, `rows_above_the_budget_go_to_the_temporary_file` |
| 11 steps with 8 failed runs of 6 MB, `on-fail` and `pre-post=50,50`, `--jobs` 1 and 8, `--max-ram` auto and 8M, old and new program | same bytes on both outputs |
| `cargo test --release -p lohuwika-cli -- --skip speed_medium --skip speed_slow` | 1021 passed; 0 failed, and the medium test of `record_on_fail`: 1 passed; 0 failed |
| `cargo clippy -q --workspace --all-targets -- -D warnings` | clean |

Peak RSS, 51 steps of 200000 rows, all pass, `--max-ram 8M --jobs 32`, median of 5, two series:

| `--record` | Before | After |
|---|---|---|
| `on-fail` | 122 and 117 MiB, 0.8 and 1.0 s | 23 and 21 MiB, 1.8 and 2.1 s |
| `all` | 43 and 35 MiB | 38 and 38 MiB |

## Test changes

None.

## Open problems

- `on-fail` with a small budget takes longer, because fewer runs go at once. This is what the option asks for.
- Without `--max-ram` the peak stays near 100 MiB with 32 jobs: the budget is 60 % of the free RAM.
