# 376 - Summary

- Result: `nng::tests::listening_sends_nothing` passes beside the other tests.
- Merged into: dev. Version impact: none.
- Last complete progress: commit `cce7e8a5`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the test waits up to 5 s for the end of the listener | likely a program started by another test holds a copy of the socket until its `exec` |
| 2026-12-31 | `accept` does not wait | with a `listening` that never connects the test hung for ever |

## Tests

C1: 50 runs of all unit tests, 4 at a time: passed in all. C2, C3: three wrong versions of `listening` fail the test (a byte sent; always true with
and without a connection).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `cce7e8a5` (Linux, local; one batch with 074, 114, 023, 377) | 4510 passed, 4 failed, 30 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52888894688 at `cce7e8a5` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

## Test changes

TC-376-1, see [TEST_CHANGES.md](../../../docs/TEST_CHANGES.md).

## Open points

In the runs `a_finished_run_leaves_no_program_behind` failed once: LoHuWiKa#378.
