# 232 - Stepper motor: signals, detent torque, step loss - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Reference values are computed by a committed script
`crates/lohuwika-cli/tests/data/motors/reference.py` (numpy allowed in the script
only, not in the build) and stored in `reference.json`; tests compare
against that file.

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika-libcheck check --deny-warnings library/
./target/release/lohuwika library-test library/ --part generic_motor_dc
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika-libcheck check --deny-warnings library/` | exit 0, 4 motor ids present, license/source fields set |
| C3 | R2 | positive | Each adjustable parameter of the four parts set to its `min` and `max` in turn (generated test), 1 ms tran | no engine error, all outputs finite |
| C7 | R4 | positive | Each part, steady-state run | every signal named in R6/R10/R12/R14 exists as a column, finite for the whole run |
| C32 | R1 | positive | Existing reference tests of DC and stepper | `library-test` PASS, tolerances in the part files unchanged (`git diff` shows no `rel_tol`/`abs_tol` change) |
| C28 | R14 | positive | Stepper, ideal current sequence for 20 full steps at 50 steps/s, no load | final `angle_deg` = 20 * 360 / steps_per_rev within 0.2 deg; `steps` = 20 +- 0.1 |
| C29 | R15 | positive | Stepper static: phase A at current I, rotor held 0.9 deg from equilibrium (use `angle` stimulus via locked inertia + preset) | `torque_el` = `k_m*I*sin(N_r*0.9 deg)` within 1 % |
| C30 | R14 | negative | `+detent` off (default) | `torque_el` of C28 case unchanged to 1e-12 relative; existing stepper test passes |
| C31 | R14 | negative | `steps_per_rev=0` | `error[E0202]` |
| C36 | R15 | negative | Stepper, load torque 3 x holding torque, 20 full steps | rotor loses steps: `steps` < 19 at the end (limit check), no engine error |

## Required tests

- `mot232_c28` ... `mot232_c36` in `crates/lohuwika-cli/tests/motors.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances are not loosened; wrong reference values lead to a decision, not an edit.
