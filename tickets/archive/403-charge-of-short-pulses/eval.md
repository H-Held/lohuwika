# 403 - Method trap loses charge of very short pulses - Eval

## Setup

`cargo build --release --locked`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | netlist above, `trap` and `gear`, pulse at 0, 1 and 3600 s | 2 V within 1e-3 |
| C2 | R1 | positive | C1 with largest step 1 us, 1 ms and 1 s | 2 V within 1e-3 |
| C3 | R2 | negative | golden files and suite50 against `dev` | same bytes |
| C4 | R1 | negative | the old rule | C1 fails with `trap` |

## Required tests

- `cargo test --workspace`

## Done when

- All checks and required tests pass.
