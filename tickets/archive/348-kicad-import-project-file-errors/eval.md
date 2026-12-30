# 348 - Bug: KiCad import ignores an unreadable project file; pad warnings repeat - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | a folder named `<project>.lohuwika.toml` | E1498, exit 1 |
| C2 | R1 | positive | no project file | import as before |
| C3 | R2 | negative | footprint pads 5, 6, 5 without pins | each warning once |
| C4 | R2 | positive | the example project | same warnings as before |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
