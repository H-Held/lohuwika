# 263 - Currents of pins are slow with many diodes - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | median of 5 runs before and after, 100 and 400 diodes | time recorded in `SUMMARY.md`, cost of the probe below 50 % |
| C2 | R2 | negative | pin currents of the tests `pin_current` before and after | no bit differs |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
