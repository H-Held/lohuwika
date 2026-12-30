# 351 - Security: lohuwika-mcp trusts KiCad sockets in `/tmp/kicad` by a stat before connect, and takes `lib_id` path parts

- Status: in-progress
- Difficulty: medium (security, Linux and Windows)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/351-mcp-kicad-socket-and-lib-id-paths
- Merge into: dev
- Needs: none
- Related: 021, 022, 025, 026, 329
- Decision: none
- Version impact: Z

## Goal

(1) `src/kicad.rs` checks the owner of a KiCad socket with `symlink_metadata` before it connects, and a missing path counts as own. Nobody checks the owner of `/tmp/kicad`. Another local user can place or swap `api.sock` between the check and the connect, get `KICAD_API_TOKEN`, and answer `GetKiCadBinaryPath` with any file, which `find_cli` then starts as `kicad-cli`. (2) `src/footprint.rs` and `src/pcb_edit.rs` join `lib_id` parts from the client into paths unchecked, so `Lib:../../x` reads any `.kicad_mod` file, and the error tells whether a path exists. Found by reading in cleanup 329 (findings 021-1, 022-1). Security: tell Henry (WORKFLOW.md, Dennis's AI).

## Requirements

- R1: lohuwika-mcp sends the token only to a KiCad socket whose peer runs as the same user, checked on the connected socket (peer credentials), not by a stat before.
- R2: a `lib_id` whose library or name has `/`, `\`, `..` or a second `:` is refused with a fixed error that names no path.
- R3: normal sockets and `lib_id` values work as before.
- Positive and negative test for every requirement.

## Edge cases and errors

- Windows named pipes: the check of that platform, or a recorded reason why it is not needed.

## Affected areas

- `crates/lohuwika-mcp/src/kicad.rs`, `src/checks.rs`, `src/footprint.rs`, `src/pcb_edit.rs`, tests, `docs/api/mcp.md`, `CHANGELOG.md`. Coordinate with the locks of 025, 026 and 343 (same crate).

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
