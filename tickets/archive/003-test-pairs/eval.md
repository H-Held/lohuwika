# 003 - Missing test pairs - Eval

## Setup

Rust setup in [TESTING.md](../../../docs/TESTING.md).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | compare `docs/TEST_PAIRS.md` with the CLI help and `lohuwika-libcheck codes` | every command and every code has a row |
| C2 | R1 | negative | temporary copy: remove the row of one code, repeat C1 | the missing code is found |
| C3 | R2 | positive | `cargo test --workspace --release --locked` | exit 0, all listed tests ran |
| C4 | R2 | negative | for one new test per crate: temporary copy with a deliberately wrong implementation, run the test | each test fails on its assertion |
| C5 | R3 | positive | run the CI check on the real state | exit 0 |
| C6 | R3 | negative | temporary copy: remove one negative test name, then use an unknown one, run the check each time | exit 1 each time, exact error from R3 |

## Required tests

- all

## Done when

- All checks and required tests pass.
