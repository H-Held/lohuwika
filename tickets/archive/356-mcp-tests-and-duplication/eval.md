# 356 - lohuwika-mcp: missing tests and duplicated code found by cleanup 329 - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | all mcp tests | pass, same texts |
| C2 | R2 | negative | the listed error paths | exact codes and texts |
| C3 | R3 | negative | temp folder before and after `cargo test -p lohuwika-mcp` | no new files |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
