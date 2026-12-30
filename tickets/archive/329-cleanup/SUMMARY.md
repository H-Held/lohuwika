# 329 - Summary

- Result: cleanup after 067 to 340 (28 tickets): 12 findings fixed, no behaviour change. 17 bugs found by reading went to the tickets 344 to 354 (done). Missing tests: 355. `lohuwika-mcp`: 356. Report: [2026-12-28-329-cleanup.md](../../../docs/reviews/2026-12-28-329-cleanup.md).
- Merged into: dev. Version impact: none.
- Last complete progress: `tickets/329-cleanup/PROGRESS.md` at commit `25947382`.

## Findings

Every finding with file, kind and result is in the report. In short:

| Findings | Result |
|---|---|
| 335-1, 335-2, 335-3, 335-5, 339-1, 242-2, 242-4, 242-8, 240-3, 319-1, 031-4, 336-1 | fixed here |
| bugs 067-1, 031-1, 316-1, 081-1, 242-1, 242-7, 240-1, 049-2, 021-1, 022-1, 021-2, 024-1, 024-2, 042-1, 335-10, 317-1, 315-1 | new tickets 344 to 354 |
| missing tests | new ticket 355 |
| `lohuwika-mcp` | new ticket 356 |
| rest | kept or skipped, with reason in the report |

## Decisions

| When | What and why |
|---|---|
| 2026-12-28 | Scope: all 28 merged tickets that no cleanup had reviewed, not only the 5 of `Related` |
| 2026-12-30 | Taken over by a new session on Dennis's order. The work of the earlier session was read again and kept as it is |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `25947382` (Linux, local) | 4175 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52779123397 at `25947382` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |

No benchmark: no finding was about speed on a hot path.

## Test changes

None. One comment in `cli/tests/tolerance.rs` corrected; two copies of a test helper are one now.

## Not verified, open points

- Skipped files for the next cleanup, and the tickets it has to review: end of the report.
- Windows-only code was read, not run by hand; the Windows CI is green.
