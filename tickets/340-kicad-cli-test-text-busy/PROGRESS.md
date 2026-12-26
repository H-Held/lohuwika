# 340 - Progress

Updated: 2026-12-26 16:20 UTC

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
- 2026-12-26 16:00 UTC: LoHuWiKa#022 merged into `dev` with commit `a06974d8` (TC-022-2). It already writes the
  same four helpers by a `/bin/sh -c 'cat > "$0" && chmod 755 "$0"'` child. Coordinator: no duplicate code.
  Merged `dev`; the own helper (`write_program`, `src/test_support.rs`) and TC-340-1 are dropped.
- R1 against TC-022-2: the stress test on `a06974d8^` (test applied by patch): 4 of 5 runs failed with
  `Text file busy (os error 26)`; on the merged branch: 20 of 20 pass.
- R2: fixed by TC-022-2 (child writes, no retry). Product starts no file it wrote.
- R3: `timeout_kills_the_whole_group` unchanged.
- Kept: the stress test only. CHANGELOG (Z); TASKS INT-10.

## Next step

Full run in the shared lock, CI, merge.

## Decisions and assumptions

- 2026-12-26: fix all four script writers of `lohuwika-mcp`, not only `kicad_cli`. Why: same race, same crate,
  same helper.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-mcp --lib kicad_cli::tests::scripts_start`, old helper, 5 runs | 5 times `test result: FAILED. 0 passed; 1 failed` |
| same, own helper (dropped later), 20 runs | 20 times `test result: ok. 1 passed; 0 failed` |
| same on `a06974d8^`, 5 runs | 4 failed with `Text file busy (os error 26)`, 1 passed |
| same on the branch after the merge of `dev` (TC-022-2 helper), 20 runs | 20 times `test result: ok. 1 passed; 0 failed` |
| `cargo test --release --locked -p lohuwika-mcp` | all ok; lib `52 passed; 0 failed` |

## Test changes

None. TC-340-1 was dropped with the own helper (see State); the only code change is a new test.

## Open problems

- Two tickets carry the number 340 on `dev` (`340-kicad-cli-test-text-busy`, `340-windows-mcp-state-folder-acl`).
