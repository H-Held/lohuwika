# 404 - `robust`: open and short of a coupled inductor - Eval

## Setup

`cargo build --release --locked`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | transformer with `K`, `short` of the open secondary | the primary current grows as with the leakage `L1 (1 - k^2)` within 5 % |
| C2 | R1 | positive | `open` of the primary | no current, the secondary has no voltage; no E1452 |
| C3 | R2 | positive | board with `coupling=on` | no fault ends with E1452 |
| C4 | R3 | negative | inductor without `K` | same netlist after the fault as before |

## Required tests

- `cargo test -p lohuwika-spice -p lohuwika-cli`

## Done when

- All checks and required tests pass.
