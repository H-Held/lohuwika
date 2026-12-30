# 345 - Bug: `--period-cache --progress=json` says `cache.enabled: false` in progress lines of the general solver - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | a netlist for the general solver with `--period-cache --progress=json` | every progress line has `enabled: true` |
| C2 | R2 | negative | the same without `--period-cache` | every line has `enabled: false` |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
