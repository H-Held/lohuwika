# 353 - Bug: `run` of a folder without a project file exits 1 without a message; `test` gives E1012 where `run` gives E1051 - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `run` of a folder named `x.lohuwika.toml` without a project file | E1303 line, exit 1 |
| C2 | R2 | negative | `test` with `.step param x ...` and no `.param x` | the E1051 line of `run` |
| C3 | R3 | positive | `test` with a valid `.step` | E1012 as before |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
