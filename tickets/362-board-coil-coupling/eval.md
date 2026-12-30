# 362 - Magnetic coupling between copper parts of the board - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | pulse into coil 1, coil 2 open | voltage of coil 2 = M di/dt within 2 % |
| C2 | R1 | negative | `from` and `to` of coil 2 swapped | voltage has the other sign |
| C3 | R2 | positive | `coupling=off` | byte-identical to today |
| C4 | R2 | negative | `coupling=maybe` | error names `off` and `on`, exit 1 |
| C5 | R3 | positive | two square coils, 3 distances | M within 2 % of the formula |
| C6 | R3 | negative | checker fed M x 1.05 | rejected |
| C7 | R4 | positive | 10 coils | smallest eigenvalue above 0, run ends |
| C8 | R4 | negative | matrix with k = 1.2 fed to the check | E1552, exit 1 |

## Required tests

- new test file of this ticket in `crates/lohuwika-cli/tests/`, all tests of `lohuwika-layout`

## Done when

- All checks and required tests pass.
