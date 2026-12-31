# 395 - `lohuwika calc` prints five and six digits for large values - Eval

## Setup

`cargo test --release --locked -p lohuwika-cli --lib`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `digits4` of 1234.5678 and 9999.4 | `1235`, `9999` |
| C2 | R1 | positive | `digits4` of 9999.6, 12345.6 and 999949 | `1.000e4`, `1.235e4`, `9.999e5` |
| C3 | R1 | negative | the old limit of 6 digits | C2 fails |

## Required tests

- `cargo test -p lohuwika-cli`

## Done when

- All checks and required tests pass.
