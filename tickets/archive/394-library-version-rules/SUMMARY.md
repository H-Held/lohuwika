# 394 - Summary

- Result: prereleases have the order of SemVer 2.0.0 section 11, also for numbers of any length. `library/SPEC.md` says the rule of `^` for major version 0.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `37d6357e`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the SPEC changes for `^`, not the code | assumption of the ticket: it is the usual rule |

## Tests

`t394_prereleases_have_the_order_of_semver` (all pairs of 12 versions; fails with the comparison as text), `t394_caret_keeps_the_first_number_that_is_not_0` (also reads the sentence in the SPEC).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `37d6357e` (Linux, local; one batch with 393 to 397) | 4639 passed, 4 failed (the 4 tests of `lohuwika-layout --test field` that need a browser; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 53012620778 at `37d6357e` | Linux, Windows, cargo deny: success |

## Test changes

None.
