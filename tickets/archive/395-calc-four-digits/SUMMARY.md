# 395 - Summary

- Result: every value of the text output of `lohuwika calc` has 4 significant digits: 12345.6 gives `1.235e4`.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `37d6357e`.

## Tests

`t395_every_value_has_four_digits`; fails with the old limit of 6 digits (C3).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `37d6357e` (Linux, local; one batch with 393 to 397) | 4639 passed, 4 failed (the 4 tests of `lohuwika-layout --test field` that need a browser; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 53012620778 at `37d6357e` | Linux, Windows, cargo deny: success |

## Test changes

None.
