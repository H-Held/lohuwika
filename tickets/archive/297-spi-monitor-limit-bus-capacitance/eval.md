# 297 - Bug: SPI power monitor ends the run with E1470 because of the bus capacitance - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | 100 pF at SDO, clock 1 MHz | exit 0, frames read right |
| C2 | R2 | negative | SDO at a source that takes more than 10 mA for over 1 µs | E1470 with exact text, exit 3 |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
