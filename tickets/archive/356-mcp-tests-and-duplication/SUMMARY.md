# 356 - Summary

- Result: `lohuwika-mcp` has no duplicated code of the list of cleanup 329 any more, and tests for the messages and limits without one.
- Merged into: dev, in one batch (355, 356). Version impact: none.
- Last complete progress: `tickets/356-mcp-tests-and-duplication/PROGRESS.md` at commit `09c142ce` (table: finding and what was done).

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | Started before 025 and 026 are merged. `rd.md` allows it with the agreement of the lock holder: both locks belong to dennisclaude1, and Dennis ordered 356 now. Their branches were not touched; a trial merge has conflicts only in the files that had them before (changelog, tasks, test changes, board) |
| 2026-12-30 | `get_int64`, `get_double`, `Writer::boolean` moved into the test module of `proto.rs`: only the tests use them, so the test stays unchanged |
| 2026-12-30 | Linux: `kicad-cli` is reaped after its process group was killed (`waitid` with `WNOWAIT`), so the process id cannot belong to another program. Feature `process` of `nix`, no new package. Other systems as before |
| 2026-12-30 | One difference for a broken answer: the edit tools read the list of open documents as strictly as `run_drc`. A field of a wrong type gives `unexpected answer from KiCad: ...`, before it was an empty text |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `861f9111` (batch 355, 356; Linux, local) | 4265 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52787944117 at `861f9111` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| unit tests with an empty `TMPDIR` | 77 passed, no file left |

## Test changes

None. No assertion and no expected value changed; the fake KiCads share `tests/common/nng.rs`.

## Not verified, open points

- 025 and 026 merge without a new text conflict, but were not compiled on top of this.
- `tests/activity_fake` of 026 is a fifth copy of the fake NNG server; it can use `tests/common/nng.rs` after its merge.
- No run against a real KiCad (LoHuWiKa#334).
