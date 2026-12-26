# 340 - Progress

Updated: 2026-12-26 15:30 UTC (later 15:45)

## State

- Branch created from `origin/dev`.
- Cause: `kicad_cli` tests write their script with `std::fs::write` in the test process. A child that another test
  thread forks at that moment inherits the write descriptor until its `exec`. Starting the script then gives
  `ETXTBSY`. Same helper pattern in `src/lohuwika.rs` (`run_tests::script`), `tests/common/mod.rs`
  (`lohuwika_stub`) and `tests/kicad_checks.rs` (`script`).
- Product code starts only `kicad-cli` and `lohuwika` found on the system; it never starts a file it wrote
  (`layout.rs` writes a config file only).

- R1: new test `kicad_cli::tests::scripts_start_while_other_threads_spawn` writes and starts 50 scripts while 4
  threads start `true`. With the old helper: 5 of 5 runs failed (`Text file busy (os error 26)`, 4 of 50 scripts).
- R2: `write_program` (`src/test_support.rs`, `tests/common/mod.rs`) writes a `.source` file, a `cp` child copies
  it to the program path, then `chmod 755` by path. Used by all four helpers. No retry. 20 of 20 stress runs pass.
- R3: `timeout_kills_the_whole_group` unchanged.
- TC-340-1 recorded; CHANGELOG (Z); TASKS INT-10.

## Next step

Full run in the shared lock, CI, merge.

## Decisions and assumptions

- 2026-12-26: fix all four script writers of `lohuwika-mcp`, not only `kicad_cli`. Why: same race, same crate,
  same helper.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-mcp --lib kicad_cli::tests::scripts_start`, old helper, 5 runs | 5 times `test result: FAILED. 0 passed; 1 failed` |
| same, new helper, 20 runs | 20 times `test result: ok. 1 passed; 0 failed` |
| `cargo test --release --locked -p lohuwika-mcp` | all ok; lib `52 passed; 0 failed` |

## Test changes

- TC-340-1: script helpers write through a `cp` child. Recorded at the helpers, TEST_CHANGES.md, board, commit.

## Open problems

- Two tickets carry the number 340 on `dev` (`340-kicad-cli-test-text-busy`, `340-windows-mcp-state-folder-acl`).
