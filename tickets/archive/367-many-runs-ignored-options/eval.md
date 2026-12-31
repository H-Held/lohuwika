# 367 - Bug: `run --mc`, `--wc` and `.step` ignore `--ac-format`, `--noise-detail` and `--strict` - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `run --mc 2 --ac-format ri`, `run --wc --noise-detail`, a `.step` netlist with `--ac-format ri` | exit 2, exact text, no file written |
| C2 | R2 | negative | `run --mc 2 --strict` with a violated link | refused, or exit 3 with E0800 |
| C3 | R3 | positive | `run --mc 2 -o out.csv` | same bytes as before |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
