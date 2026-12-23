# 034 - Progress

Updated: 2026-12-23 02:35 UTC

## State

Code, tests, fixture and docs are complete. Two old tests need a test change (below).

## Next step

Test changes TC-034-1 and TC-034-2, full run, merge.

## Decisions and assumptions

- 2026-12-23: the name of an entry is `<cap>:<ic>`. R1 has no `name`, but groups and the compare need one.
- 2026-12-23: ground pad without pins in the config: net name with `GND` or `VSS`, or `0`; else the net with
  more pads; else the second pad. R1 does not say which capacitor pad is the supply.
- 2026-12-23: `rated_by` is `routed` or `placement only`. `rating` stays one word.
- 2026-12-23: a missing track and a rating `bad` are no findings. R6 names only the missing net. `open` names
  the first two pads without copper.
- 2026-12-23: only one net shared, both pads on one net, or a pin on another net: own messages, also rated `bad`.
- 2026-12-23: rating uses the values as written in the answer (4 decimals), so both agree at a limit.
- 2026-12-23: `--assign` with an entry that the config has: the config wins, because it may name pins.
- 2026-12-23: `--assign` with `--group` is refused (E0706): a new entry is in no group.
- 2026-12-23: `--save-config` only adds text to the end of the file, after the run succeeded and after the new
  text was parsed as a check. A write error is E0705.
- 2026-12-23: `ok` limits below the `good` limits are an error (E0705).
- 2026-12-23: `loops.rs`: the values of a way are functions now, used by both tools. Several pads with the same
  number: the way starts at the chosen one.

## Rejected approaches

- `worst` as plain names: the compare appends names of the baseline without a sign that they are gone.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test decoupling` | 19 passed; 0 failed |
| `cargo test --release -p lohuwika-layout`, fast tests | all passed, except `unknown_tool_is_an_error` (test change) and 4 browser tests of `field` (no browser here) |
| `cargo test --release -p lohuwika-cli --lib --test layout_cli --test test_pairs`, fast tests | 86, 12 and 3 passed; 1 failed: `kelvin_through_the_cli` (test change) |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |

## Test changes

Not done yet, needed: the message of E0706 lists all tools, and `decoupling` is a new one. In both tests
the expected list gets `, decoupling` after `loops`; code and exit stay.

- TC-034-1: `unknown_tool_is_an_error` (`crates/lohuwika-layout/tests/info.rs`).
- TC-034-2: last part of `kelvin_through_the_cli` (`crates/lohuwika-cli/tests/layout_cli.rs`).

## Open problems

- The test board is written by a script and was not opened in KiCad. The eval asks for a KiCad 10 board.
- Windows was not tested.

- 2026-12-23: test changes TC-034-1 and TC-034-2 done, see docs/TEST_CHANGES.md.
