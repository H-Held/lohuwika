# 018 - Progress

Updated: 2026-12-22 20:30 UTC

## State

Done. The detector is `crates/lohuwika-core/src/pattern.rs`, the options are in
`crates/lohuwika-cli/src/steady_cmd.rs`. Page: `docs/api/steady.md`.

## Next step

Merge after 011 (the branch contains it).

## Decisions and assumptions

- 2026-12-22: detector on the rows (`RowSink`), new default method `done` ends the run.
- 2026-12-22: the level follows the last period, not the first window: a converter starts up there.
- 2026-12-22: `buck.cir` was chosen without ringing. With other filters `v(out)` gave the period up to
  0.6 % off, because the output still drifts when it counts as settled.

## Rejected approaches

- Mean of several periods as `period_s`: not closer on drifting outputs.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test steady` | 18 passed; 0 failed |
| 5 circuits against the base `8ba1c69` | CSV equal |
| run time without the option, median of 11 | +0.9 % |

## Test changes

None.

## Open problems

- Ideal switch and diode without capacitance around an inductor: 8e9 V at the switching node.
