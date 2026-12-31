# 380 - Summary

- Result: `create_part` keeps 0.15 mm between all pads of its packages and refuses what it cannot know. Smaller errors of R3 to R10 fixed.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `93aede47`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | a corner pad loses length at its heel, not at its toe | the toe carries the joint one can see and solder |
| 2026-12-31 | a QFP or QFN that is not square is E1433 | its name does not say how many pins are on which side; `pads` works |
| 2026-12-31 | a drill has to be smaller than both sides of its pad | before, a hole could be wider than its copper |

## Tests

6 tests with `t380` in the name (`create_part.rs`, `kicad_checks.rs`). All 6 fail with the old code (seen 2026-12-31).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `93aede47` (Linux, local; one batch with 379, 102, 381) | 4538 passed, 4 failed (browser), 30 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52895827356 at `93aede47` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

Not checked: the new pads in a real KiCad, and against the datasheet of a real QFN.

## Test changes

None.
