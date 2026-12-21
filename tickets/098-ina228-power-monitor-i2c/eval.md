# 098 - Power monitor core (INA228, INA229): ADC, registers, energy and charge - Eval

## Setup

`cargo build --release --locked`; `lohuwika-libcheck library/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C3 | R2 | positive | 5.000 mV across IN+/IN−, ADCRANGE 0, read VSHUNT | raw value 16000 (5 mV / 312.5 nV) ±1 LSB |
| C4 | R2 | negative | 200 mV across shunt, ADCRANGE 0 | VSHUNT at full scale, the DIAG_ALRT flag recorded in the part data is set, run exit 0 |
| C5 | R2 | positive | step on the shunt voltage, conversion time 1052 µs, no averaging | register unchanged until the first conversion end after the step; full new value at the latest at the second conversion end |
| C7 | R3 | negative | SHUNT_CAL = 0 | CURRENT reads 0, as the real chip |
| C8 | R3 | positive | constant 10 A, 12 V for 1 s, read ENERGY and CHARGE | 120 J and 10 C ± 1 % |
| C9 | R4 | positive | read manufacturer ID and device ID registers | values equal the datasheet values in the part data |
| C10 | R4 | negative | write to a read-only register, read back | value unchanged |

## Required tests

- `all`

## Done when

- All checks pass; CHANGELOG entry (Y).
