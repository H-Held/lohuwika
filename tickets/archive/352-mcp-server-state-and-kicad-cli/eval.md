# 352 - Bug: lohuwika-mcp: stale state folders break `confirm`; relative `KICAD_CLI`; wait errors reported as timeout - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | one live server and one stale folder | `confirm 1` reaches the live server |
| C2 | R1 | negative | two live servers | `more than one lohuwika-mcp runs (...)` |
| C3 | R2 | positive | `KICAD_CLI=./fake` in the server folder | the check runs |
| C4 | R3 | negative | unit test with a failing wait | `check_failed` |
| C5 | R4 | negative | config check file in a folder that cannot be written | the new text with the path |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
