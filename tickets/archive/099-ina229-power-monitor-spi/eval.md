# 099 - 20-bit power monitor with SPI (compatible INA229) - Eval

## Setup

`cargo build --release --locked`; `lohuwika-libcheck library/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika-libcheck library/` | part passes, reference tests run |
| C2 | R1 | negative | temp copy of the part data without pin `SDO` | libcheck fails with the existing missing-pin code |
| C3 | R2 | positive | read device ID over SPI | INA229 value from the part data |
| C4 | R2 | negative | same read on the 098 part over I²C | INA228 value (IDs differ) |
| C5 | R3 | positive | mode 1 read of CURRENT in example R4 | 10 A ± 0.5 % |
| C6 | R3 | negative | CS raised after 12 clocks | no register change, SDO high-Z after CS high |
| C7 | R3 | negative | clock 1.5× maximum | notice `notice: U1: SPI clock ... above maximum ...` |
| C8 | R4 | positive | `lohuwika run examples/ina229-shunt/...` | `.check` PASS |
| C9 | R4 | negative | temp copy with check limit 9 A ± 0.5 % | `.check` FAIL |

## Required tests

- `all`

## Done when

- All checks pass; CHANGELOG entry (Y).
