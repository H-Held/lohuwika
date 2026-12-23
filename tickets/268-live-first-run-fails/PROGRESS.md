# 268 - Progress

Updated: 2026-12-23 03:40 UTC

## State

Code, tests and docs are ready. The full run is open.

## Next step

Full run, review, merge.

## Decisions and assumptions

- 2026-12-23: `--live` reads the names of the measurements from the `.meas` and `.check` lines of the flat netlist, not
  from the first run that can be built. The lines are the same in every run. So the names are also known when no run
  can be built, and the line of run 1 is right with any `--jobs`. It also saves one import.
- 2026-12-23: when no run can be built, `yield` is 0, not null. `docs/api/live.md` says null only without a `.check`.
- 2026-12-23: a netlist with a wrong `.meas` line (E1002, E1003) stops every run. Its named checks now also say `fail`.

## Rejected approaches

- Take the first run that can be built: up to one more import per run, and no names when all fail.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli -- --skip speed_medium --skip speed_slow` | all passed, `live`: 10 passed; 0 failed |
| `the_first_run_cannot_be_built`, `no_run_can_be_built` with the old `step_cmd.rs` | both FAILED, as wanted |
| example of the ticket, `--jobs 1` | run 1 `{"m":"fail"}`, statistics of `m`, yield 0.667 |
| all runs valid, `.step` and `--mc 20`, `--jobs 1`, old and new program | same bytes |
| `cargo clippy -q --workspace --all-targets -- -D warnings` | clean |

## Test changes

None.

## Open problems

None.
