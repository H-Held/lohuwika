# 349 - Bug: `route --zone-vias` adds a second via on a second run - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | board with a blocked inner ring, two runs | the second run adds 0 vias |
| C2 | R2 | negative | a pad far from every via | one via added |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
