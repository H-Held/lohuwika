# 113 - Summary

- Result: `lohuwika live` watches a board file and runs the layout checks and, with `--netlist` and `--mc`, a Monte Carlo analysis
  with values of the layout (`[[live.param]]`) on every change. One JSON line per result, each with `board_rev`.
- Merged into: dev, in one batch with 323, 324, 326, 327. Version impact: Y.
- Last complete progress: `tickets/113-live-placement-analysis/PROGRESS.md` at commit `666d24a7`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | The first state is `board_rev` 0 | a view needs a result before the first change |
| 2026-12-23 | One thread watches and writes, a second calculates; a line passes only for the newest state | a line of an old state cannot slip through (R4) |
| 2026-12-23 | Cancel when new content is first seen, not after the 300 ms | R4 asks for 200 ms |
| 2026-12-23 | The content decides, not the time stamp | stamps of 1 s or 2 s can hide a second change |
| 2026-12-23 | An unreadable or half written board is E1420 with `reason`, then it goes on | the ticket names no line for a half written file |
| 2026-12-23 | Line `params`; without a value of the layout the one of the netlist, with code and reason | a silent fall back would be wrong |
| 2026-12-23 | Same seed for every state | two states differ only by the layout |
| 2026-12-23 | `--netlist` and `--mc` need each other, `.step` is refused, config and netlist are read at the start only | not in the ticket; documented |
| 2026-12-23 | E1423 (no plain R or L), E1424 (no usable value); a closed output and Ctrl+C end with 0 | cases the ticket does not name |

## Rejected approaches

- A crate for file events: polling with std is enough.
- Cancel after the debounce: too late for R4.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `ce7f4931` (batch of 323, 324, 326, 327, 113 on `dev` with 342; Linux, local) | 3973 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52721443904 at `ce7f4931` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| C1, save to last check, 200 parts, 5 moves, 3 runs, machine loaded | medians 0.327, 0.337, 0.763 s (limit 1 s); two single values above it: 1.024 and 1.241 s |
| C6, end of the save to last line of the old state | medians 0.008 to 0.012 s, largest 0.019 s (limit 0.2 s) |
| mutation: old states not filtered; cancel flag never set | unit tests fail, as wanted |

C1 to C9, C11: `live_board.rs`, `live_cmd` unit tests, `lohuwika-layout/tests/live.rs`. C10 skipped, as the eval allows: the
event channel of eda#004 does not exist.

## Test changes

- TC-113-1: a unit test and two helpers in `step_cmd.rs` fill the new field `cancel`; no expected value changed.

## Not verified, open points

- The boards are written by the test, not saved by KiCad. macOS was not run.
- A closed standard output is seen only at the next line, so an idle program ends at the next change.
- Under load single changes can take longer than the 1 s of R2.
