# 340 - Progress

Updated: 2026-12-26 15:30 UTC

## State

- Branch created from `origin/dev`.
- Cause: `kicad_cli` tests write their script with `std::fs::write` in the test process. A child that another test
  thread forks at that moment inherits the write descriptor until its `exec`. Starting the script then gives
  `ETXTBSY`. Same helper pattern in `src/lohuwika.rs` (`run_tests::script`), `tests/common/mod.rs`
  (`lohuwika_stub`) and `tests/kicad_checks.rs` (`script`).
- Product code starts only `kicad-cli` and `lohuwika` found on the system; it never starts a file it wrote
  (`layout.rs` writes a config file only).

## Next step

Stress test with the old helper (must fail), then write scripts through a `cp` child (emu#103).

## Decisions and assumptions

- 2026-12-26: fix all four script writers of `lohuwika-mcp`, not only `kicad_cli`. Why: same race, same crate,
  same helper.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet.

## Open problems

- Two tickets carry the number 340 on `dev` (`340-kicad-cli-test-text-busy`, `340-windows-mcp-state-folder-acl`).
