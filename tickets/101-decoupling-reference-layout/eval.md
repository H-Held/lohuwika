# 101 - Decoupling: manufacturer reference layout, per-pin assignment, DC-DC hot loop - Eval

## Setup

`cargo build --release --locked`. Test boards in the layout test data: one
STM32-like IC with 4 VDD pins and caps; one buck converter; one board copy
with a cap moved 4 mm away.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | config with 4 `power_pins` | 4 result rows, one per pin, distances equal hand measurement ±0.05 mm |
| C2 | R1 | negative | `power_pins = ["U1.99"]` | exit 1, `error E1320: pad 'U1.99' not found on the board` |
| C3 | R2 | positive | `[[hot_loop]]` on the buck board | `routed` input loop (cap + → `vin_pin` → `gnd_pin` → cap −) not `null`, area equals hand value ±5 %, rating given |
| C4 | R2 | negative | `switch_pin` on a wrong net | finding `hot_loop_net_mismatch`, exit 0 |
| C5 | R3 | positive | `lohuwika-libcheck` with a part that has `reference_layout` | passes |
| C6 | R3 | negative | temp copy with `offset_mm = [1]` | libcheck fails with the invalid-field code, names `offset_mm` |
| C7 | R4 | positive | IC part with `reference_layout`, run without `--reference` | finding `hint_reference_layout` with source text |
| C8 | R4 | negative | IC part without `reference_layout` | no hint |
| C9 | R5 | positive | `--reference` on the good board | no `reference_deviation` |
| C10 | R5 | negative | `--reference` on the board copy with a cap moved 4 mm | `reference_deviation` for that role, deviation 4.0 mm ±0.05 |
| C11 | R6 | positive | `--compare` good vs moved | moved is `worse` |
| C12 | R6 | negative | `--compare` board with itself | `same` |
| C13 | R2 | positive | buck board with `switch_pin`, `inductor`, `output_cap` | output loop listed with area equal to hand value ±5 % |
| C14 | R2 | negative | `[[hot_loop]]` without `vin_pin` | exit 1, `error E0705: invalid config <file>:<line>: ...` naming `vin_pin` |
| C15 | R2 | negative | `vin_pin` on a net the input cap does not touch | finding `hot_loop_net_mismatch`, exit 0 |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
