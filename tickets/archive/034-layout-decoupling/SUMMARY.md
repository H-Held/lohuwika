# 034 - Summary

- Result: `lohuwika layout decoupling <board>` measures the distance of decoupling capacitors to the supply pin
  of their IC and the loop over supply and ground pin, and rates them `good`, `ok` or `bad`. `--assign C5:U3`
  adds entries for one run, `--save-config` writes them into the config.
  Docs: [layout.md](../../../docs/api/layout.md#tool-decoupling-capacitors-at-their-ic-lohuwika034).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/034-layout-decoupling/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the name of an entry is `<cap>:<ic>` | groups and the compare need a name, R1 has none |
| 2026-12-23 | ground pad: pins of the config, else net name (`GND`, `VSS`, `0`), else the net with more pads, else the second pad | R1 does not say which pad is the supply |
| 2026-12-23 | `rated_by`: `routed` or `placement only`; `open` names the pads without copper | `rating` stays one word |
| 2026-12-23 | a rating `bad` or a missing track is no finding | R6 names only the missing net |
| 2026-12-23 | `--assign`: an entry of the config wins; not with `--group` | the config may name pins; a new entry is in no group |
| 2026-12-23 | `--save-config` only adds to the end of the file, after a successful run and a check of the new text | no loss of user data |
| 2026-12-23 | rating uses the 4 decimals of the answer | answer and rating agree at a limit |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test decoupling` (C1 to C13) | 19 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs` | 13 passed; 3 passed |
| clippy, whole workspace | clean |
| full local run after the merge of `dev`, without 4 browser tests (no browser here, CI runs them) | 2485 passed 0 failed 16 ignored (batch of 264 262 263 034 086) |

## Test changes

TC-034-1 (`unknown_tool_is_an_error`) and TC-034-2 (last part of `kelvin_through_the_cli`): the expected tool list of
E0706 gets `decoupling`; code and exit stay. See [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Not verified, open points

- The test board is written by a script and was not opened in KiCad. No board of a user was checked.
- Windows was not tested locally.
- The limits of the rating are assumed values (R4).
- 101 can start.
