# 370 - Summary

- Result: `.hb` takes delayed `wifi` and `rfam` sources. A sine without a frequency gives E1153, unused tables of a part give a warning.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `289805b5`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | `l_vs_current` of coupled windings warns too | same cause as the bead tables |

## Tests

Three new tests failed on the old code (E1157, `invalid sine parameters`, no warning).

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `289805b5` (Linux, local) | 4431 passed; 4 failed (browser tests of `lohuwika-layout --test field`, no Chromium on this machine, run in CI); 25 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI [52872682220](https://github.com/H-Held/lohuwika/actions/runs/52872682220) at `289805b5` | Linux, Windows, cargo deny: success |

## Test changes

None.
