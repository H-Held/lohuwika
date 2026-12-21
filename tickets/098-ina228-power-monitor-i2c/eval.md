# 098 - 20-bit power monitor with I²C (compatible INA228) - Eval

## Setup

`cargo build --release --locked`; `lohuwika-libcheck library/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika-libcheck check library/` | part passes, reference tests run |
| C2 | R1 | negative | temp copy of the part data with ADCRANGE `7` | libcheck fails with the existing invalid-field code and names the field |
| C3 | R2 | positive | 5.000 mV across IN+/IN−, ADCRANGE 0, read VSHUNT | raw value 16000 (5 mV / 312.5 nV) ±1 LSB |
| C4 | R2 | negative | 200 mV across shunt, ADCRANGE 0 | VSHUNT at full scale, the DIAG_ALRT flag recorded in the part data is set, run exit 0 |
| C5 | R2 | positive | step on the shunt voltage, conversion time 1052 µs, no averaging | register unchanged until the first conversion end after the step; full new value at the latest at the second conversion end |
| C6 | R3 | positive | example R7: CURRENT_LSB, SHUNT_CAL as datasheet, read CURRENT | 10 A ± 0.5 % |
| C7 | R3 | negative | SHUNT_CAL = 0 | CURRENT reads 0, as the real chip |
| C8 | R3 | positive | constant 10 A, 12 V for 1 s, read ENERGY and CHARGE | 120 J and 10 C ± 1 % |
| C9 | R4 | positive | read manufacturer ID and device ID registers | values equal the datasheet values in the part data |
| C10 | R4 | negative | write to a read-only register, read back | value unchanged |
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
