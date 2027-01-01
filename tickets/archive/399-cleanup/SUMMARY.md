# 399 - Summary

- Result: review of 373, 389, 393 to 397: no new fault from them; three older bugs (400 to 402); 6 places cleaned up without change of behaviour. Report: [2026-12-31-399-cleanup.md](../../../docs/reviews/2026-12-31-399-cleanup.md).
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `345f4845`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | unit tests in `src/` not touched | locked by #392 |

## Tests

CSV of the 50 circuits of suite50 before and after, with one and all cores: same bytes (100 of 100).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `345f4845` (Linux, local; one batch with 399 to 402) | 4647 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser here; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI run 53020366479 at `345f4845` | Linux, Windows, cargo deny: success |

## Test changes

None.
