# 042 - Progress

Updated: 2026-12-26 UTC

## State

Locked. Design done, implementation starts.

## Next step

Module `crates/lohuwika-mcp/src/layout.rs`: tools `layout_loops`, `layout_decoupling`,
`layout_crossings`, `layout_dc` (read), `layout_config_set` (edit). Tests in
`crates/lohuwika-mcp/tests/layout_tools.rs` with an own fake KiCad.

## Decisions and assumptions

- 2026-12-26: call `lohuwika_layout::run` in process (the CLI calls the same function and
  writes its `stdout` unchanged), not the `lohuwika` binary. No LoHuWiKa install needed.
- 2026-12-26: board copy as in 024 (`SaveCopyOfDocument` into a private temp folder); config
  and baselines from the project folder of the live board.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet.

## Open problems
