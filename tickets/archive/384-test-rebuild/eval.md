# 384 - Test rebuild, first round: faster runs, tests per level, exact references - Eval

## Setup

`cargo build --release --locked`. Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | tests of the glob against the filtered full tree | same files |
| C2 | R1 | negative | patterns without a match and wrong patterns in the same tests | same result and error as before |
| C3 | R2, R3 | positive | `python scripts/test-levels.py --check <log of the full run>` | 0 differences |
| C4 | R2 | negative | `python scripts/test-levels-selftest.py` | wrong inputs are found |
| C5 | R4 | positive | full test run | all pass |
| C6 | R4 | negative | `test_targets.rs` with a file that is not registered | the file is named |
| C7 | R5 | positive | output files before and after | same bytes |
| C8 | R5 | negative | wrong part in a library with only the needed parts | the test fails |
| C9 | R6 | positive | limit tests | all balances hold |
| C10 | R6 | negative | parts with a deliberate error | each balance reports it |
| C11 | R7 | positive | `cargo test -p lohuwika-layout --release --locked --test dc_exact` | all pass |
| C12 | R7 | negative | wrong reference value in the same tests | reported as different |
| C13 | R8 | negative | diff against `dev` | no protected file, no removed test name |

## Required tests

- All tests, all time classes.

## Done when

- All checks and required tests pass.
