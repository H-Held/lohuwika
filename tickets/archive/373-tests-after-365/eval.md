# 373 - Missing and weak tests found by cleanup 365 - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 to R5 | positive | run the new tests | all pass |
| C2 | R1 to R5 | negative | change each piece of code that a new test covers | the test fails |
| C3 | R1 | negative | `git log --grep=Test-Change` | every changed old test is recorded |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
