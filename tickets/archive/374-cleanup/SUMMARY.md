# 374 - Summary

- Result: 18 tickets and `crates/lohuwika-mcp/` reviewed. 1 new ticket (375), 9 findings fixed, about 50 lines less code, no change of behaviour.
- Merged into: dev. Version impact: none.
- Last complete progress: commit `2aed1d82`.

## Findings

All findings with file, kind and result: [report](../../../docs/reviews/2026-12-31-374-cleanup.md).

- Bug with its own ticket: Ctrl+C leaves programs and folders of `lohuwika-mcp` (375).
- Refactors: temporary folder, end of a program, lock, control channel, board messages, checks of `layout scenario`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | no test is changed or added | Henry plans the test rebuild; missing tests are ticket 373 |
| 2026-12-31 | 366 to 372 were added to the scope | they were merged on the same day; only one cleanup ticket may be open |
| 2026-12-31 | files that 221, 358 and 359 changed stay as they are | areas of Henry |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `2aed1d82` (Linux, local) | 4434 passed, 5 failed (4 need a browser, 1 time limit under load, see below), 25 ignored |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | ok |
| CI 52876572935 at `2aed1d82` | Linux, Windows, cargo deny: success |

The negative tests of the reviewed tickets are part of these runs. They are unchanged, so codes and messages are the same (C4).

Failed in the full run: the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI), and
`c19_check_of_the_clean_example_writes_nothing` (limit 1 s, took 2.0 s) while another build ran on the machine. Repeated without it on the
same commit: 5 of 5 passed in 0.2 s, `project_sidecar` 45 passed, 0 failed.

## Test changes

None.

## Skipped files (for the next cleanup)

- 047: `layout` `field`, `nearfield`. 080: `layout` `peec`, `crates/lohuwika-math/`. 200: shooting, `cli/src/step_cmd.rs`.
- Files of 221, 358, 359, `layout/src/coil/` (362), all tests. What was not read is in the report.
