# 359 - Summary

- Result: prototype `LOHUWIKA_STEP=code`, off by default: `solve_s` 1.09 to 1.77 times faster, same bytes. [Review](../../../docs/reviews/2026-12-30-whole-circuit-machine-code.md).
- Merged into: dev, in one batch (221, 358, 359)
- Version impact: none
- Last complete progress: none, local experiment before the ticket

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-30 | Environment variable, no option | prototype |
| 2026-12-30 | Only the loops around Newton for nonlinear circuits | the device loops are vectorised already |
| 2026-12-30 | On by default, other modes, long runs: 364 | needs 192 first (same files) |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` (batch of 221, 358, 359 with `dev`, Windows) | sum: 4114 passed; 0 failed; 20 ignored |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `LOHUWIKA_STEP=code cargo test -p lohuwika-core --release --locked --no-fail-fast` | sum: 655 passed; 0 failed; 2 ignored |
| suite50 and `rc_ladder_300.cir`, `--threads 1` and `auto`, with and without the variable | 102 of 102 pairs with the same bytes |

## Test changes

None.

## Not verified, open points

- The residual check, old and new, accepts an infinite solution value in some rows. Effect not examined: 364.
- 192 changes `compiled/mod.rs` too: a merge conflict there.
