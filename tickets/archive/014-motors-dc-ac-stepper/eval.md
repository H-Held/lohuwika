# 014 - DC motor and common motor rules - Eval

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
| C1 | R1 | positive | `lohuwika-libcheck check --deny-warnings library/` | exit 0, the motor ids of the ticket present, license/source fields set |
| C2 | R1 | negative | Part file with `id = "motor_dc_vendor"` (temp copy of library) | libcheck fails on the id rule (`generic_` prefix) with its existing code |
| C3 | R2 | positive | Each adjustable parameter of the parts of the ticket set to its `min` and `max` in turn (generated test), 1 ms tran | no engine error, all outputs finite |
| C4 | R2 | negative | `inertia=0` on DC motor | `error[E0202]: parameter 'inertia' = 0 outside [1e-12, ...]` |
| C5 | R3 | positive | DC: 12 V, `load_torque` `.stim steps 0:0 0.5:0.02` | `speed` drops at 0.5 s to value of R8 formula within 0.5 %; step edge within 1 ns |
| C6 | R3 | negative | `.stim X1 load_torque constant 500` (max 100) | value clamped to 100, `W0260 drive 'load_torque' of 'X1' clamped to [-100, 100] <n> times` |
| C7 | R4 | positive | Each part, steady-state run | every signal named in the signal requirement of the part exists as a column, finite for the whole run |
| C8 | R4 | negative | Probe `s(X1.not_a_signal)` | existing probe error, exit 1, no CSV |
| C9 | R5 | positive | DC at 12 V, `t_load` 0.02, steady (after 10 x tau_m) | `|p_el - (p_loss_cu + p_loss_fric + p_loss_extra + p_mech)| <= 0.5 % * |p_el|` |
| C10 | R7 | negative | `+brush_drop`, `v_brush` 15 V on a 12 V supply | motor does not turn: `|speed|` < 1e-6 rad/s and `|i_arm|` < 1e-6 A at 1 s (brush drop blocks, no reverse current) |
| C11 | R6,R8 | positive | DC 12 V: `r_winding`=1.2, `k_e`=`k_t`=0.03, `friction`=1e-5, `t_load`=0.02, J=1e-4 | steady `speed` equals R8 formula within 0.5 %; time to 63.2 % of final speed equals `tau_m` within 2 % |
| C12 | R8 | positive | Same motor, rotor locked (`inertia` 1e3) | `i_arm` at 10 x L/R equals `V/R` within 0.5 % |
| C13 | R8 | negative | Same motor with `k_e` = 0 (min 0 allows it) | no NaN; steady `i_arm` equals `(V)/R` within 0.5 % (back-EMF term really is zero) |
| C14 | R7 | positive | `+brush_drop`, 12 V, no load, v_brush 1 V | `speed` equals formula with `V - v_brush` within 0.5 % |
| C15 | R7 | negative | Feature `-brush_drop` (default) | `speed` of C11 case unchanged to 1e-12 relative; both existing reference tests of the part pass |
| C16 | R7 | positive | `+thermal`, `r_th`=2 K/W, `c_th`=10 J/K, `tc_cu`=0.0039, 20 degC ambient, constant copper loss 5 W | `temp_winding` at 5 x (r_th*c_th = 20 s) = 20 + 5*2 = 30 degC within 2 %; `r` rises with temperature |
| C17 | R7 | negative | `+thermal` with `c_th`=0 | `error[E0202]` (min of `c_th` > 0) |
| C32 | R1 | positive | Existing reference tests of the part | `library-test` PASS, tolerances in the part files unchanged (`git diff` shows no `rel_tol`/`abs_tol` change) |
| C33 | R5 | negative | Test copy of the DC part with 5 % error injected into `p_loss_cu`; run C9 | closure check fails (the test asserts the failure and the deviation > 0.5 %) |
| C34 | R6 | negative | DC unpowered (0 V, locked) | `efficiency` = 0 and finite, `speed` = 0, no NaN in any signal |

## Required tests

- `mot014_c01` ... `mot014_c34` in `crates/lohuwika-cli/tests/motors.rs` (long ones with class `speed_medium`)
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances are not loosened; wrong reference values lead to a decision, not an edit.
