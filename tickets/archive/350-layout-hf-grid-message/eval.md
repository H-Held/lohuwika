# 350 - Bug: `layout hf` names `grid_mm` in E0901 instead of `[hf] peec_grid_mm` - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `layout hf --freq 0` with a tiny `peec_grid_mm` | E0901 naming `peec_grid_mm` |
| C2 | R2 | positive | `layout dc` with a tiny `grid_mm` | E0901 text unchanged |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
