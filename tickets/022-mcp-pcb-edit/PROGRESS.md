# 022 - Progress

Updated: 2026-12-26 UTC

## State

- Code in `crates/lohuwika-mcp`: own modules `board.rs` (open board, items, nets, commit),
  `msg.rs` (owned protobuf message for round-trip edits), `footprint.rs` (fp-lib-table,
  `.kicad_mod` to `FootprintInstance`, move/rotate/flip of a footprint with its children),
  `confirm.rs` (R4), `pcb_edit.rs` (6 tools). Shared files touched minimally: `lib.rs`
  (mods), `cli.rs` (`--confirm`, `confirm`, `pending`, tool registration), `error.rs`
  (3 codes), `proto.rs` (int64, double, packed helpers), `tools.rs` (`Kind::Points`).
- Fake KiCad board `tests/pcb_fake/mod.rs` (commits, undo stack, request record, failure
  modes), protoc fixture `tests/fixtures/kicad-10.0.8-board.txt`, own test footprint
  library, `tests/pcb_edit.rs` with C1 to C17. `real_kicad_edit` (ignored) for #334.
- Docs: docs/api/mcp.md section "PCB edit tools", TEST_PAIRS, CHANGELOG, TASKS; #334 got
  R5, R6.

## Next step

Merge origin/dev, full test run, eval, SUMMARY, archive, merge.

## Decisions and assumptions

- 2026-12-26: KiCad 10.0.8 has no IPC request that loads a library footprint;
  `FOOTPRINT::Deserialize` takes every child at board coordinates from the message. So
  `pcb_place_footprint` reads the `.kicad_mod` itself (project and global `fp-lib-table`)
  and sends the whole footprint. `pcb_move_item` moves the children too (KiCad would keep
  their old coordinates). Read from the KiCad 10.0.8 source of the fork (behaviour only).
- 2026-12-26: Error codes -32011 `edit_refused`, -32012 `edit_not_confirmed`. No open
  board: -32008 `no_document`, `no open document`, the same code, name and text as
  LoHuWiKa#024 (024 has -32008 to -32010).
- 2026-12-26: `UnpackNet` in KiCad creates an unknown net, so the net is checked first
  with `GetNets` (`net 'X' not found`).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-mcp --lib` | 49 passed |
| `cargo test -p lohuwika-mcp --test pcb_edit -- --skip speed_slow` | 27 passed |

## Test changes

- TC-022-1: `c1_initialize_and_tools_list` (`tests/mcp_stdio.rs`) expects the six edit
  tools after the three read tools, each description with its level. Evidence: R1. See
  docs/TEST_CHANGES.md.

## Open problems

- No real KiCad here: real checks go to LoHuWiKa#334.
