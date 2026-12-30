# 346 - Bug: `.ac`, `.loop` and `.noise` drop `l_vs_current` of a part with bead tables without a message - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `.ac` of a test part with both tables | the warning (or the curve value) as decided |
| C2 | R2 | negative | `.ac` of a part with only bead tables | same bytes as before |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
