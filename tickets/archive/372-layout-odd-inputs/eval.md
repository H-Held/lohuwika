# 372 - Bug: `layout coil` and `dc` with board thickness 0, `layout thermal` with a tiny `--png-every` - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | a board with a via and `(thickness 0)` | same result as with 1.6 mm |
| C2 | R1 | negative | the same board with 0.8 mm | other resistance of the via |
| C3 | R2 | negative | the call of (b) | E0903, exact text, no file |
| C4 | R2 | positive | `--png-every 0.5` | 3 images as before |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
