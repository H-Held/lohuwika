# 186 - Results moved to the temporary file: a failed read gives zeros instead of NaN - Eval

## Setup

Release build of the ticket branch, commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | test: spill a block, make the read fail (test hook or truncated file) | NaN rows or the documented error, no zeros |
| C2 | R2 | negative | `unpacked` with a zero buffer of a real block's length | NaN rows |
| C3 | R3 | positive | suite50 `same` against `dev` | 50 of 50 |

## Required tests

- tests for C1 and C2; all fast tests

## Done when

- All checks and required tests pass.
