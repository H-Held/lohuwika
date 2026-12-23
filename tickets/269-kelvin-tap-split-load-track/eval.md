# 269 - Kelvin check: load track in two pieces gives a false finding - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | load track from the tap point, one piece and two pieces with a corner in the pad centre | both depth 0.1 mm, no finding |
| C2 | R2 | positive | tests of LoHuWiKa#258 | unchanged |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
