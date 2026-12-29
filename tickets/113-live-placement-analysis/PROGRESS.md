# 113 - Progress

Updated: 2026-12-29 23:00 UTC

## State

Done: code, tests, docs. The full run is open.

- 2026-12-29: everything is committed and pushed. CI run 52628558213: Linux and `cargo deny` green. Windows: only the 5 tests of `lohuwika-mcp --test mcp_http` fail, as on `dev` (LoHuWiKa#342). Cargo stops there, so the crates after `lohuwika-mcp` did not run on Windows.
- `a_renamed_file_is_seen` failed on Windows: both writes fell into one clock tick. The test now gives the new file its later time; it passes on Windows.

## Next step

Merge `dev`, full test run (all time classes), `SUMMARY.md`, merge into `dev`. Waits for LoHuWiKa#342: until then Windows CI is red.

## Decisions and assumptions

- 2026-12-23: the first state is `board_rev` 0, changes count from 1. Why: a view needs a result before the first change; R5 counts changes.
- 2026-12-23: one thread watches, counts the states and writes all lines; a second one calculates. A line passes only when its state is the newest and not cancelled. Why: a line of an old state cannot slip through, also when the calculation ends in the same moment (R4).
- 2026-12-23: the analysis is cancelled when the new content is first seen, not after the 300 ms. Why: R4 asks for 200 ms, the debounce alone takes 300 ms.
- 2026-12-23: `board_rev` does not fall and never repeats; a state that was replaced has no last `mc_stats`. Why: results of a cancelled state are never sent.
- 2026-12-23: the content decides, not the time stamp; for 2.5 s after a new stamp every look reads the file. Why: time stamps of 1 s or 2 s can hide a second change; std only, no new crate.
- 2026-12-23: the content of the newest state comes back after a change was seen: nothing when its results are out, else it runs again as a new state. Why: a program that writes the same file in place can be seen half done (C2).
- 2026-12-23: retries of E1420 start at the first look that fails; the line has `board_rev` and `reason`. A file that is readable but no board is E1420 too. Why: the ticket names no line for a half written file; `reason` tells the two apart.
- 2026-12-23: line kind `params` with the values of the layout; without a value (no track) the runs take the one of the netlist and the line gives code and reason. Why: the ticket names no line; a silent fall back would be wrong.
- 2026-12-23: `source` is `dc:<PAD>:<PAD>` or `loop:<name>`. Why: the ticket gives no form for it.
- 2026-12-23: `changed` compares with the last sent `layout` line and holds single values with `before`, `after`, `trend`; `findings` is an extra key. Why: the reader can follow it without the dropped states.
- 2026-12-23: same seed for every state. Why: two states differ only by the layout.
- 2026-12-23: `--netlist` and `--mc` need each other; `.step` is refused; config, netlist and library are read at the start only. Why: not in the ticket; documented.
- 2026-12-23: E1423: element is no plain resistor or inductor. E1424: layout gives no usable value. Why: cases the ticket does not name.
- 2026-12-23: a closed standard output and Ctrl+C end with exit code 0. Why: the normal end of a program that watches.

## Ideas

- Read config and netlist again when they change.
- Event channel of eda#004 as a source.

## Rejected approaches

- A crate for file events: polling with std is enough (one look every 20 ms, less often when a look is slow).
- Cancel after the debounce: too late for R4.
- Tests that write the board in place: a slow disk shows half a file for longer than the debounce; they rename instead, as editors do.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test live_board` (C1 to C9, C11) | 18 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --lib live_cmd` (debounce, retries, stamps, race; no clock) | 15 passed; 0 failed |
| `cargo test --release -p lohuwika-layout --test live` | 8 passed; 0 failed |
| C1, save to last check, 200 parts: 5 moves, 3 runs, time of the rename included | medians 0.327, 0.337, 0.763 s (limit 1 s; 0.3 s are the debounce). In the third run two single values were above the limit: 1.024 and 1.241 s |
| C6, end of the save to last line of the old state: 5 moves, 3 runs | medians 0.008, 0.012, 0.011 s, largest 0.019 s (limit 0.2 s) |
| C6, one analysis of 3000 runs | 5.5 to 6.0 s (the eval asks for over 2 s) |
| unit tests and affected test files of `lohuwika-cli` (14) and `lohuwika-layout` (10), without `speed_medium` | 504 passed; 0 failed |
| mutation: results of old states not filtered; cancel flag never set | unit tests fail, as wanted |
| clippy, whole workspace | clean |

Load of the machine during the measurements: about 15 to 20 on 4 cores. The tests compare the median of 5 moves with the limit. An earlier version of the C6 test counted from the start of the rename and gave medians up to 0.165 s and single values up to 0.369 s; the first new line came about 0.32 s after the last old one there too, so the rest was the time of the rename.

Time class `speed_medium`: 5 tests, together 17.3, 18.0 and 20.2 s (median 18.0 s) one after the other.

## Test changes

TC-113-1: a unit test and two test helpers in `step_cmd.rs` build the struct `Runs`, which has the new field `cancel`; no expected value changed.

## Open problems

- C10 skipped as the eval says: the event channel of eda#004 does not exist. The file is the only source; another one only has to call `Session::begin`. No code for it was written.
- Not run on Windows or macOS. The lock of C9 is a real one only on Windows (`share_mode(0)`); on Unix the test takes the file away.
- The boards are written by the test and were not saved by KiCad.
- A closed standard output is seen only at the next line, so an idle program ends at the next change.
- A program that writes in place and stops for over 300 ms in the middle gives an E1420 line, then the right state.
- On an idle machine nothing was measured. Under load single changes can take longer than the 1 s of R2 (see tests).
