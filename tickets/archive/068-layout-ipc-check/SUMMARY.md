# 068 - Summary

- Result: `layout dc --ipc-check` compares every track width with IPC-2221. Finding `ipc2221_width`, `--strict` gives exit 3.
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `9a1bc79`, `tickets/068-layout-ipc-check/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | the current is the sum of the cell face flows between both sides of a cut across the track | loses no current at any angle |
| 2026-12-22 | the cut moves along the segment when a pad, via or area covers the centre | they are ideal conductors without a known flow; a stitching via must not hide a track |
| 2026-12-22 | segments on copper without a sink are not listed | they carry no current |
| 2026-12-22 | `--delta-t` without `--ipc-check` is a usage error | same as `--strict` |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-layout --test dc_ipc` | 7 passed; 0 failed |
| `cargo test -p lohuwika-layout --test dc` | 19 passed; 0 failed (036 unchanged) |
| `cargo test -p lohuwika-cli --test layout_cli` | 10 passed; 0 failed |
| C11: `k` 0.05 instead of 0.048 | 3 tests of `dc_ipc` and 1 of `calc_cli` fail |
| CI on the last commit (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests of `field.rs`, which CI runs) | 1901 passed 0 failed 16 ignored |

eval.md: C1 to C13 pass. C6: 035 is not merged yet.

## Test changes

TC-068-1: `E0960` in the expected code list of `doc_covers_the_dc_tool_and_its_codes`.

## Not verified, open points

None.
