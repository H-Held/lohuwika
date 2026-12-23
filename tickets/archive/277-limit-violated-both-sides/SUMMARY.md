# 277 - Summary

- Result: when a value leaves the range of a limit on both sides, the time (`.dc`: the point) in E1470 is the first one on
  the side that the message names. Docs: [ratings.md](../../../docs/api/ratings.md#limits-a-part-declares).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/277-limit-violated-both-sides/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | still one line per limit, for the side with the value furthest outside | R2; the number of messages stays |
| 2026-12-23 | the lines are sorted by the time they show | as documented |
| 2026-12-23 | `outside` in the JSON report stays the total time on both sides | not in the ticket |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test loads` (C1, C2) | 19 passed; 0 failed |
| the new test with the old `limits.rs`, then with the old `dc_cmd.rs` | fails both times |
| `cargo test --release -p lohuwika-spice -p lohuwika-cli`, fast tests | 1294 passed; 0 failed; 3 ignored |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2593 passed 0 failed 17 ignored (batch of 273 277 265 269 270) |

## Test changes

None.

## Not verified, open points

- `LimitCheck` was not timed. The new work is done only in rows where a value is outside.
