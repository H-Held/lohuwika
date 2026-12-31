# 409 - A jump at the end of a pulse has the value before it - Eval

## Setup

`cargo build --release --locked`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | value at each event of 500 periods, delay 0 and 1 ms, rise 0 and 0.1 us | `low` at the end of every pulse |
| C2 | R1 | negative | the code before | C1 fails |
| C3 | R1 | negative | one step of the smallest size before the event | `high` |
| C4 | R2 | positive | the same for `wifi` | value after the jump |
| C5 | R1 | positive | suite50 | same bytes |

## Required tests

- all tests of `lohuwika-core`

## Done when

- All checks and required tests pass.
