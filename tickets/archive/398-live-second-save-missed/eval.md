# 398 - `lohuwika live` once did not see the second save of a board - Eval

## Setup

Windows. `cargo test --release --locked -p lohuwika-cli --test live_board --no-run`, then the test program directly, beside a build with all cores.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the reason in `SUMMARY.md` | a run or a small program shows it |
| C2 | R2 | positive | two saves 0, 10, 100 and 500 ms apart, same size | the last state is analysed |
| C3 | R2 | negative | the fault from R1 put back in | C2 fails |
| C4 | R3 | positive | 200 runs of the test under load | all pass |

## Required tests

- `cargo test -p lohuwika-cli --test live_board`

## Done when

- All checks and required tests pass.
