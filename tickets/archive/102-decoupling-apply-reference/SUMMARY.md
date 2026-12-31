# 102 - Summary

- Result: `lohuwika layout decoupling <board> --reference --apply [--dry-run]` moves the capacitors to the reference layout in the KiCad that has the
  board open, and saves.
- Merged into: dev. Version impact: Y.
- Last complete progress: commit `93aede47`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the moves go through `pcb_move_item` in the same process: `lohuwika-cli` uses the library `lohuwika-mcp` | one place for board edits, nothing to install |
| 2026-12-31 | unsaved changes: KiCad's copy of the board is compared with the file | KiCad has no message for them. A file KiCad 10 never wrote differs too: save it once |
| 2026-12-31 | new E1327 (board not open in KiCad), E1328 (KiCad refuses a move or the save) | no text in the ticket |
| 2026-12-31 | `lohuwika: error: --apply needs --reference` | prefix of every wrong command line; the ticket has it without |
| 2026-12-31 | the messages of the two findings begin with their name | the text output shows only messages |
| 2026-12-31 | nothing to move, or `--dry-run`: no KiCad needed, no backup | nothing changes |

## Tests

C1 to C13: `crates/lohuwika-mcp/tests/layout_apply.rs`, 12 tests, the real program with a fake KiCad.

With the real KiCad 10.0.8 (by hand, 2026-12-31): two capacitors 4 mm away; E1325 before KiCad wrote the file once; dry run changes nothing; then
`apply: 2 moved, 0 blocked, 0 deviations left`, place and rotation as in the reference, backup equal to the file before; a second run moves nothing.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `93aede47` (Linux, local; one batch with 379, 380, 381) | 4538 passed, 4 failed (browser), 30 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52895827356 at `93aede47` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

Not checked: Windows with KiCad (the tests with the fake need a Unix socket).

## Test changes

None.
