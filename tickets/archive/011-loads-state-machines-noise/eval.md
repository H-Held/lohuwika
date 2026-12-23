# 011 - Loads and curves in the engine - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Test parts for edge cases live in
`crates/lohuwika-cli/tests/data/loads/` (test-only parts, `generic_*` ids).

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika library-test library/
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | Fixed-current load 20 mA on 5 V source, op | source current = 20 mA within 1e-6 relative |
| C2 | R1 | negative | Branch with `mode = "curve"` and key `expr` (belongs to another mode) | validator error E0004, exit 1 |
| C3 | R2 | positive | Power load P = 1 W, v_min 0.5 V, V ramped 2..12 V (PWL, `.tran` 10 ms) | I = 1/V within 1e-6 relative at every stored point |
| C4 | R2 | negative | Same load at V = 0.1 V | I = V / (0.5^2/1) = 0.4 A within 1e-6 relative; not 10 A (limit v_min checked) |
| C13 | R6 | positive | `generic_fan_4pin` with duty 50 % | current = linear interpolation of its CSV at 50 % within 1e-6 relative |
| C14 | R6 | negative | Curve file with x column 0, 2, 1 | `error[E0092]`, text names the column and `2 is followed by 1` |
| C15 | R6 | negative | Curve file missing | `error[E0090]`, text names the file |
| C18 | R7 | positive | `lohuwika library-test library/` | all `load` parts without a state machine `PASS`; `SKIP` only for state machines (229) and noise (230) |
| C24 | R8 | positive | C3 run | column of the branch current exists, equals the source current within 1e-6 relative |
| C25 | R8 | negative | probe `s(X1.nothing)` | existing probe error, exit 1, no CSV |
| C19 | R7 | negative | Copy `library/`, change an expected value of `generic_fan_4pin` by +10 %, run on the copy | `error[E0206]` (from LoHuWiKa#010), exit 1 |

## Required tests

- `library_reference_tests`, `library_reference_tests_detects_wrong_value` (from 010)
- Tests `lib011_c01` ... `lib011_c25` in `crates/lohuwika-cli/tests/loads.rs`
- Golden test and CLI golden test unchanged and passing.

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Every new E-code has an `explain` text and a negative test.
