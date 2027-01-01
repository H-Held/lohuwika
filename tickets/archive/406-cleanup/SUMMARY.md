# 406 - Summary

- Result: review of 360, 362, 400 to 404: two bugs (tickets 408, 409); 9 places cleaned up without change of behaviour, 4 new tests. Report: [2026-12-31-406-cleanup.md](../../../docs/reviews/2026-12-31-406-cleanup.md).
- Merged into: dev. Version impact: none.
- Last complete progress: commit `da708531`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | unit tests in `src/` not touched, except for a helper in `tree.rs` that a moved function needs | locked by #392 |
| 2026-12-31 | the test folder helpers of the board tests stay double | R4: no test change without need |

## Tests

New: `hidden_pads_two_nets_and_bare_vias_are_named`, `cells_times_parts_have_a_limit`, `an_arc_has_the_resistance_of_its_length`,
`coupling_and_parasitics_together`. suite50 with one and all cores: same bytes (100 of 100). Net with 60 parts: same bytes, 2.35 s before, 2.09 s after (median of 5).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `da708531` (Linux, local; one batch with 406, 408, 409) | 4713 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser on the machine), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 53040832549 at `da708531` | Linux, Windows, cargo deny: success |

## Test changes

None.
