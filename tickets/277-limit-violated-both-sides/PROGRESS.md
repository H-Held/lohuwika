# 277 - Progress

Updated: 2026-12-23 03:10 UTC

## State

Implemented, affected tests run. Not committed by the agent.

## Next step

Review, full run, merge.

## Decisions and assumptions

- 2026-12-23: still one line per limit, for the side with the value furthest outside. Its time is the first one on
  that side.
- 2026-12-23: the lines are sorted by the time they show.
- 2026-12-23: `outside` in the JSON report stays the total time outside on both sides, as documented.
- 2026-12-23: a value that jumps from one side to the other between two rows keeps one uninterrupted time outside for
  `min_time`, as before. The first time on the new side is where the straight line crosses its limit.

## Rejected approaches

- One line per side: changes the number of messages.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-spice -p lohuwika-cli`, fast tests | 1294 passed; 0 failed; 3 ignored |
| `cargo test --release -p lohuwika-cli --test loads` | 19 passed; 0 failed |
| the new test with the old `limits.rs` | fails: `first at 0 s`, not `0.005 s` |
| the new test with the old `dc_cmd.rs` | fails: `first at v1 = -1`, not `v1 = 5` |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |

## Test changes

None.

## Open problems

None.
