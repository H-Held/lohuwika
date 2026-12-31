# 396 - Summary

- Result: the test no longer needs luck. The program was right.
- Merged into: dev. Version impact: none.
- Last complete progress: commit `37d6357e`.

## Reason (R1)

Every run of the test took 2 ms. Two runs are open at once only when a second thread goes on within these 2 ms, and the system does not promise that. Shown: with threads that start 20 ms apart the old test gives `(100, 1)` instead of `(200, 2)`, because the first thread does all runs alone. The failure on Windows itself was not repeated: 200 runs of the old test on one core beside two busy loops passed on Linux.

## Tests

The runs after the first one wait until the expected number was open at the same time, at the latest 10 s; a second round starts the threads 20 ms apart. C2: 500 runs on one core beside two busy loops passed (Linux; before the second round was added). C3: a budget for one result only fails with `(100, 1)`.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `37d6357e` (Linux, local; one batch with 393 to 397) | 4639 passed, 4 failed (the 4 tests of `lohuwika-layout --test field` that need a browser; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 53012620778 at `37d6357e` | Linux, Windows, cargo deny: success |

## Test changes

- TC-396-1: see above; the expected values are unchanged.
