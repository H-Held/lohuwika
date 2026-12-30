# 347 - Bug: exact linear steps skip the check of the solver settings (endless loop with `max_step` 0) - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `max_step = 0`, `stop = 0` and `max_step = inf` with `linexact`, test with a timeout | the error "invalid solver settings", no hang |
| C2 | R2 | positive | `same_as_default` cases | unchanged results |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
