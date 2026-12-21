# 190 - suite50 tool: `case` gives exit 2 for a CSV error, a NaN error names the other file - Eval

## Setup

Release build of the ticket branch, commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `case` where the reference CSV has a short row | exit 1 |
| C2 | R2 | negative | `compare t.csv r.csv`, `t.csv` has `1,NaN` | error names `t.csv` |

## Required tests

- unit tests in the tool for C1, C2

## Done when

- All checks and required tests pass.
