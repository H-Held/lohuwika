# 102 - Progress

State 2026-12-31: code, tests and docs done. 12 new tests with a fake KiCad pass, clippy clean. Next: merge with current `dev`, full run, CI.

## Decisions

- The moves go through `pcb_move_item` in the same process (`lohuwika-cli` uses the library `lohuwika-mcp`): one place for board edits, nothing to install.
- Unsaved changes: KiCad has no message for them. Its copy of the board is compared with the file. A file KiCad 10 never wrote differs too: save it once.
- New E1327 (board not open in KiCad) and E1328 (KiCad refuses a move or the save): the ticket has no text for them.
- `lohuwika: error: --apply needs --reference`: with the prefix that every wrong command line has.
- The findings carry their name in the message: the text output shows only messages.

## Checked with the real KiCad 10.0.8 (2026-12-31)

Two capacitors 4 mm away: E1325 before KiCad wrote the file once; dry run changes nothing; then `apply: 2 moved, 0 blocked, 0 deviations left`,
both at the place and rotation of the reference, backup equal to the file before; second run moves nothing.

Not checked: Windows (the fake needs a Unix socket).
