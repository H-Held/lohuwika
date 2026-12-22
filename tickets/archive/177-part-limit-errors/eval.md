# 177 - Parts report use outside their defined range - Eval

## Setup

`cargo build --release --locked`. Test part `lim_test` (fixture, resistor
100 Ohm between `p` and `n`): limit `v_max`, `damage`, `V(p, n)`, max 5 V;
limit `v_work`, `malfunction`, `V(p, n)`, min 2 V, `when` pin `en` above 1 V,
`min_time` 1 us.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3, R4 | positive | ramp 0 V to 10 V in 1 ms, then constant, `en` 0 V | exit 3; `error E1470: X1 (lim_test): damage: v_max: 10 V above max 5 V, first at` 0.5 ms (within one time step); output file complete |
| C2 | R4 | negative | ramp to 4.9 V, `en` 0 V | exit 0, no `E1470` |
| C3 | R1, R4 | positive | 1 V, `en` 3 V | exit 3; line with `malfunction: v_work: 1 V below min 2 V` |
| C4 | R1 | negative | 1 V, `en` 0 V (`when` false) | exit 0, no violation |
| C5 | R1 | negative | dip to 1 V for 0.5 us, `en` 3 V | exit 0 (shorter than `min_time`) |
| C6 | R1 | positive | same dip for 2 us | exit 3, `malfunction` |
| C7 | R4 | negative | exactly 5 V DC | exit 0, no violation |
| C8 | R2 | positive | `generic_ldo_regulator` with 18 V at the input (`abs_max_voltage` 16 V) | exit 3, `damage` line names the pin limit, 18 V and 16 V |
| C9 | R2 | negative | same with 12 V | exit 0 |
| C10 | R5 | positive | C1 with `--ratings warn` | exit 0, same line with `warning W1470:` |
| C11 | R5 | negative | C1 with `--ratings off` | exit 0, no line |
| C12 | R3 | positive | `.op` with 10 V | exit 3, `E1470` |
| C13 | R6 | positive | `lohuwika test` and JSON report of C1 | test failed; `limits` has name, effect, first time, worst value, time outside |
| C14 | R6 | negative | same for C2 | test passed, `limits` without violation |
| C15 | R1 | negative | libcheck: limit without `min` and `max` | `error E1471: lim_test: limit 'v_max' needs min or max` |
| C16 | R1 | negative | libcheck: `min` 6 V, `max` 5 V | `error E1472: lim_test: limit 'v_max': min must not be above max` |
| C17 | R1 | negative | libcheck: `effect = "broken"` | E0007, names file and line |
| C18 | R7 | positive | `lohuwika-libcheck library/`, all reference tests | exit 0; LDO, MOSFET, diode, capacitor have limits |
| C19 | R7 | negative | `generic_capacitor_electrolytic`, 2 V reversed | exit 3, `damage` |
| C20 | R8 | positive | C1 output with and without `--ratings off`; golden tests | byte-identical; golden unchanged |
| C21 | R8 | positive | benchmark, median of 5, release build | within R8, recorded in `SUMMARY.md` |
| C22 | R4 | positive | two instances and one in a subcircuit, all at 10 V | three lines, names `X1`, `X2`, `X3.U1` |
| C23 | R3 | negative | C2 run, violation data | no row for `v_max` |
| C24 | R8 | negative | netlist with violations, with and without `--ratings off`: compare step statistics | same accepted and rejected steps (check adds no step) |
| C25 | R7 | positive | `generic_capacitor_electrolytic`, 5 V in correct polarity | exit 0, no violation |

## Required tests

- `all`

## Done when

- All checks and required tests pass.
