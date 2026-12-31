# 376 - Test `listening_sends_nothing` fails now and then - Eval

## Setup

Linux, `cargo test -p lohuwika-mcp --release --lib --no-run`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | all unit tests of the crate, 50 runs | no failure |
| C2 | R2 | negative | `listening` sends one byte (temporary change) | the test fails |
| C3 | R2 | negative | `listening` always answers `true` (temporary change) | the test fails after the time limit |

## Required tests

- `cargo test -p lohuwika-mcp`

## Done when

- C1 to C3 pass; the test change is recorded.
