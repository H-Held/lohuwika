# 192 - Formulas in the compiled code - Eval

## Setup

Release build, commands from `docs/TESTING.md`. Base: `dev` at lock time.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `filt_l3` and `timer_l1` with interpreter (`--general` or base) and compiled formulas | equal SHA-256 of the CSV |
| C2 | R1 | negative | formula with division by zero, `ln(0)`, `sqrt(-1)` | same result or error text as the interpreter |
| C3 | R1 | negative | temporary copy: change the order of one derivative term | C1 fails |
| C4 | R2 | positive | B source built through the closure API and through the tape | same bits |
| C5 | R3 | positive | formula with a function outside R1 | `--timing` `fallback` names it, same CSV as the general solver |
| C6 | R4 | positive | `solve_s`, one core, median of 5, `filt_l3`, `timer_l1` against `dev` | at least 1.3 times |

## Required tests

- tests for C1 to C5; all tests

## Done when

- All checks and required tests pass.
