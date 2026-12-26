# 340 - Summary

- Result: the ETXTBSY race of the `lohuwika-mcp` test scripts is fixed by TC-022-2 of LoHuWiKa#022 (commit
  `a06974d8`, merged into `dev` while this ticket ran). This ticket proves it and keeps a stress test:
  `kicad_cli::tests::scripts_start_while_other_threads_spawn` writes and starts 50 scripts while 4 threads start
  programs. No other code change.
- Cause: a script written with `std::fs::write` in the test process. A child that another test thread forks at that
  moment inherits the write descriptor until its `exec`; starting the script then fails with `Text file busy`.
- Product: starts only `kicad-cli` and `lohuwika` found on the system; it never starts a file it wrote.
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `ad0a7742`, `tickets/340-kicad-cli-test-text-busy/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-26 | Own helper (`cp` child, as emu#103) for all four script writers, TC-340-1 | Same race in all four |
| 2026-12-26 | After the merge of 022: own helper and TC-340-1 dropped, the helper of TC-022-2 kept | Coordinator: no duplicate code; TC-022-2 fixes the same four places the same way (child writes) |
| 2026-12-26 | The stress test stays | It fails before TC-022-2 and passes after it, so a return of the race is found |

## Rejected approaches

- Write to a temporary name and rename: the inherited descriptor belongs to the same file (emu#103).
- Retry on ETXTBSY: hides the race.

## Tests

| Command | Result |
|---|---|
| `cargo test --release -p lohuwika-mcp --lib kicad_cli::tests::scripts_start` with the old helper (before any fix), 5 runs | 5 times `test result: FAILED. 0 passed; 1 failed`, `Text file busy (os error 26)` |
| same on `a06974d8^` with the test applied, 5 runs | 4 failed with `Text file busy (os error 26)`, 1 passed |
| same on the branch with TC-022-2, 20 runs | 20 times `test result: ok. 1 passed; 0 failed` |
| `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo deny check` | ok; ok; `advisories ok, bans ok, licenses ok, sources ok` |
| `cargo test --workspace --release --locked --no-fail-fast` at `964d3a50` (dev merged) | 3915 passed, 4 failed, 26 ignored (276 binaries); the 4 are the known `lohuwika-layout --test field` browser tests (`no headless browser`), no Chromium on this machine |
| CI run 51971376471 at `964d3a50` | Linux and cargo deny green. Windows: 1 failure, `lohuwika-mcp` `footprint::tests::library_tables` (`footprint.rs:1518`, `\\` against `/` in `no file C:\\...\\lib/My.pretty\\B.kicad_mod`), from LoHuWiKa#022, ticket 343. The 339 charge failures are gone |

## Test changes

- None in the end. Commit `ab49f154` carries `Test-Change: TC-340-1` for the own helper; the merge `0e79e8bf`
  dropped that helper and its records again, so TC-340-1 is not in `docs/TEST_CHANGES.md`.

## Open points

- Two tickets carry the number 340 on `dev`: `340-kicad-cli-test-text-busy` and `340-windows-mcp-state-folder-acl`.
