# 402 - Summary

- Result: prereleases with empty parts or numbers with leading zeros are no versions (E0014).
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `345f4845`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | none of the parts in `library/` has such a version | all library checks pass |

## Tests

`t402_only_well_formed_prereleases_are_versions` (fails with the old check), fixture `library/tests/invalid/E0014_prerelease`.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `345f4845` (Linux, local; one batch with 399 to 402) | 4647 passed, 4 failed (browser tests of `lohuwika-layout --test field`, no browser here; they pass in CI), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI run 53020366479 at `345f4845` | Linux, Windows, cargo deny: success |

## Test changes

None.
