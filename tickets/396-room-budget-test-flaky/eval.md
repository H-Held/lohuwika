# 396 - Test `c5_budget_for_two_results_holds_two` fails sometimes under load - Eval

## Setup

`cargo test --release --locked -p lohuwika-cli --lib --no-run`, then the test program directly, beside a build with all cores.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the reason in `SUMMARY.md` | a run or a small program shows it |
| C2 | R2 | positive | 500 runs under load | all pass |
| C3 | R2 | negative | budget holds only one result | the test fails |

## Required tests

- `cargo test -p lohuwika-cli`

## Done when

- All checks and required tests pass.
