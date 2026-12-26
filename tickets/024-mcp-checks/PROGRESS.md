# 024 - Progress

Updated: 2026-12-26 04:10 UTC

## State

- `src/checks.rs` (tools `run_drc`, `run_erc`, IPC messages, report parsing), `src/kicad_cli.rs`
  (find and run `kicad-cli`, time limit, process group kill). Registered in `cli.rs` only.
- Error codes -32008 `no_document`, -32009 `check_failed`, -32010 `check_timeout`.
- Fixture `tests/fixtures/kicad-10.0.8-checks.txt` by protoc (`make-kicad-checks.sh`).

## Next step

Integration tests with own fake KiCad and fake `kicad-cli` (`tests/kicad_checks.rs`), docs, eval.

## Decisions and assumptions

- 2026-12-26: KiCad 10 source read: `SaveCopyOfDocument` with `include_project` writes
  `<copy>.kicad_pro` (from memory) and copies `.kicad_dru` if missing; it answers OK even when
  the save fails, so the copy is checked on disk. Own fallback copies both when missing.
- 2026-12-26: `SavePcbCopy` calls `SaveProjectLocalSettings()`: KiCad itself rewrites the
  project's `.kicad_prl`. Not avoidable through the API; board and schematic stay untouched.
- 2026-12-26: plain KiCad schematic `GetOpenDocuments` gives only the file name; project folder
  from the PCB document or `ExpandTextVariables(${KIPRJMOD})`.
- 2026-12-26: `run_erc` always warns (no eda#002 live schematic yet).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-mcp --lib` | 42 passed |

## Test changes

None.

## Open problems

- Real KiCad checks: ticket 334.
