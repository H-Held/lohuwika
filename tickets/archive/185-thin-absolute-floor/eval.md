# 185 - `--thin`: tolerance without the absolute 1e-6 of the documentation - Eval

## Setup

Release build of the ticket branch, commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | column with peak 1e-9 and ripple 1e-10, `--thin 1e-3` | ripple rows dropped (`kept K of N` with K much below N) |
| C2 | R1 | negative | same column on `dev` before the fix | K = N (shows the bug) |
| C3 | R2 | positive | suite50 `same` base `dev` against the branch, without `--thin` | 50 of 50 |

## Required tests

- new unit test for C1 in `table_file.rs`; all fast tests

## Done when

- All checks and required tests pass.
