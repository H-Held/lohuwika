# 024 - Progress

Updated: 2026-12-26 05:10 UTC

## State

- `src/checks.rs` (tools `run_drc`, `run_erc`, IPC messages, report parsing), `src/kicad_cli.rs`
  (find and run `kicad-cli`, time limit, process group kill). Registered in `cli.rs` only.
- Error codes -32008 `no_document`, -32009 `check_failed`, -32010 `check_timeout`.
- Fixture `tests/fixtures/kicad-10.0.8-checks.txt` by protoc (`make-kicad-checks.sh`).

## Next step

Full test run (queued on the machine lock), then SUMMARY, archive, merge. Tests, docs, TC-024-1,
TC-024-2 done; 334 extended by R5 (real KiCad checks of 024).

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
| `cargo test -p lohuwika-mcp --test kicad_checks -- --skip speed_slow` | 20 passed |
| fmt, clippy (also `--target x86_64-pc-windows-gnu` for the crate), `cargo deny --locked check` | pass |

## Test changes

TC-024-1 (tool list of the binary), TC-024-2 (race in the fake KiCad of `kicad_fake.rs`).

## Open problems

- Real KiCad checks: ticket 334.
