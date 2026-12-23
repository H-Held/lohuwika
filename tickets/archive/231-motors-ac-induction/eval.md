# 231 - AC motors: 3-phase and single-phase induction machine - Eval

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
| C18 | R9,R11 | positive | 3ph test machine, load torque = `T(s=0.04)` from reference.json, 400 V 50 Hz, 3 s | steady `slip` in 0.038 .. 0.042; `torque_el` mean within 3 % of `T(0.04)`; `speed` within 0.5 % of `w_sync*(1-slip)` |
| C19 | R11 | positive | Same, `.stim X1 load_torque steps 0:0 1:<T(s=0.15)>`, 4 s | steady slip 0.15 +- 0.008 |
| C20 | R11 | negative | Load torque 1.3 x breakdown torque | rotor stalls: `speed` < 10 % of `w_sync` at the end (limit check), no engine error |
| C21 | R9 | positive | Same machine with `+delta`, 230 V line | `torque_el` equal to wye at 400 V within 1 %; terminal current `i_u` amplitude = sqrt(3) x wye value within 1 % |
| C22 | R9 | negative | Supply only `u`, `v` (w open) | no crash; `i_w` = 0 within 1e-9 A; torque pulsates (peak-to-peak > 20 % of mean) |
| C23 | R10 | positive | C18 energy closure (R5, 1 %) | `p_el = p_loss_cu_s + p_loss_cu_r + p_loss_fric + p_mech` within 1 % of `p_el` |
| C24 | R12,R13 | positive | 1ph symmetric case (a=1, aux fed 90 degrees late), 2 s | mean torque within 2 % of 2-phase reference `T(s)` at the steady slip; torque ripple pk-pk < 1 % of mean |
| C25 | R13 | positive | 1ph `turns_ratio` 1.4 with capacitor, single phase 230 V 50 Hz | ripple of `torque_el` at 100 Hz: pk-pk > 5 % of mean; mean torque > 0; motor reaches > 90 % of `w_sync` |
| C26 | R13 | negative | 1ph main winding only (aux open), rotor locked (`inertia` 1e3), mean over 1 s | `|mean torque_el|` < 1 % of rated torque (no starting torque) |
| C27 | R12 | negative | `turns_ratio=0` | `error[E0202]: parameter 'turns_ratio' = 0 outside [0.1, 5]` |
| C35 | R10 | negative | 3ph rotor locked (`inertia` 1e3), first 20 ms | `slip` = 1 within 1e-6, `efficiency` = 0 and finite, no NaN |

## Required tests

- `mot231_c18` ... `mot231_c35` in `crates/lohuwika-cli/tests/motors.rs` (long ones `speed_medium`)
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances are not loosened; wrong reference values lead to a decision, not an edit.
