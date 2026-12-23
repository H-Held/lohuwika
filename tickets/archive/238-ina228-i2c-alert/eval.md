# 238 - INA228 part: I²C slave, ALERT pin, example - Eval

## Setup

`cargo build --release --locked`; `lohuwika-libcheck library/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika-libcheck check library/` | part passes, reference tests run |
| C2 | R1 | negative | temp copy of the part data with ADCRANGE `7` | libcheck fails with the existing invalid-field code and names the field |
| C6 | R3 | positive | example R7: CURRENT_LSB, SHUNT_CAL as datasheet, read CURRENT | 10 A ± 0.5 % |
| C11 | R5 | positive | A0=GND, A1=GND, master reads with matching address | ACK, correct bytes MSB first |
| C12 | R5 | negative | master uses another address | no ACK (SDA stays high during ACK bit) |
| C13 | R5 | negative | hold time violated | notice `notice: U1: I2C timing violation at ...`, register pointer unchanged |
| C14 | R6 | positive | bus over-voltage limit 11 V, bus 12 V | ALERT active within one conversion |
| C15 | R6 | negative | bus 10 V with the same limit | ALERT inactive |
| C16 | R7 | positive | `lohuwika run examples/ina228-shunt/...` | `.check` PASS |
| C17 | R7 | negative | temp copy, check limit 9 A ± 0.5 % | `.check` FAIL with exit code of failed checks |

## Required tests

- `all`

## Done when

- All checks pass; part page in docs; CHANGELOG entry (Y).
