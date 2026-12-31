# 393 - Summary

- Result: `next_event` names every corner of every period. In the netlist of the ticket all 500 pulses have 1.00 uVs, mean value 0.1 V, for `.tran 20u 6m` and `.tran 1u 6m 0 5u`, on the compiled and the general solver.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `37d6357e`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | when no corner of the period is left, the corners of the next period follow | the quotient at the end of a period may be rounded to the period before; no other result of the function changes |
| 2026-12-31 | the `special` sources stay | they put the tolerance into the time before they round, so a corner cannot be skipped this way (read, not run) |

## Tests

`t393_c1`, `t393_c3`, `t393_corners_at_one_time_count_once` (`waveform.rs`), `t393_c2` and `t393_the_check_finds_a_missing_corner` (`gear_pulse.rs`). All five fail with the old line (C4).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `37d6357e` (Linux, local; one batch with 393 to 397) | 4639 passed, 4 failed (the 4 tests of `lohuwika-layout --test field` that need a browser; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 53012620778 at `37d6357e` | Linux, Windows, cargo deny: success |

No golden file changed. The C++ reference was not checked for the same fault.

## Test changes

None.
