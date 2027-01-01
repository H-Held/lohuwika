# 392 - Unit tests, positive and negative - Eval

## Setup

Repository root, Rust toolchain of `rust-toolchain.toml` or stable.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | positive | `cargo test --workspace --release --locked --lib --bins` | all pass |
| C2 | R2, R4 | negative | read the negative tests of the diff | each checks exact code and text, or an exact limit |
| C3 | R6 | negative | break the tested code of a sample of every package by hand | the new test fails, then passes again after the undo |
| C4 | R5 | positive | compare every new test with the tests of the same function | no duplicate |
| C5 | - | positive | `git diff dev -- crates` | only test code changed |

## Required tests

- All tests, before the merge.

## Done when

- All checks and required tests pass.
