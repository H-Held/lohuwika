# 014 - Motors: DC, AC (symmetric and asymmetric), stepper - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../docs/TESTING.md). New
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
| C2 | R1 | negative | Part file with `id = "motor_dc_vendor"` (temp copy of library) | libcheck fails on the id rule (`generic_` prefix) with its existing code |
| C3 | R2 | positive | Each adjustable parameter of the four parts set to its `min` and `max` in turn (generated test), 1 ms tran | no engine error, all outputs finite |
| C4 | R2 | negative | `inertia=0` on DC motor | `error[E0202]: parameter 'inertia' = 0 outside [1e-12, ...]` |
| C5 | R3 | positive | DC: 12 V, `load_torque` `.stim steps 0:0 0.5:0.02` | `speed` drops at 0.5 s to value of R8 formula within 0.5 %; step edge within 1 ns |
| C6 | R3 | negative | `.stim X1 load_torque constant 500` (max 100) | value clamped to 100, `W0260 drive 'load_torque' of 'X1' clamped to [-100, 100] <n> times` |
| C7 | R4 | positive | Each part, steady-state run | every signal named in R6/R10/R12/R14 exists as a column, finite for the whole run |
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
| C28 | R14 | positive | Stepper, ideal current sequence for 20 full steps at 50 steps/s, no load | final `angle_deg` = 20 * 360 / steps_per_rev within 0.2 deg; `steps` = 20 +- 0.1 |
| C29 | R15 | positive | Stepper static: phase A at current I, rotor held 0.9 deg from equilibrium (use `angle` stimulus via locked inertia + preset) | `torque_el` = `k_m*I*sin(N_r*0.9 deg)` within 1 % |
| C30 | R14 | negative | `+detent` off (default) | `torque_el` of C28 case unchanged to 1e-12 relative; existing stepper test passes |
| C31 | R14 | negative | `steps_per_rev=0` | `error[E0202]` |
| C32 | R1 | positive | Existing reference tests of DC and stepper | `library-test` PASS, tolerances in the part files unchanged (`git diff` shows no `rel_tol`/`abs_tol` change) |
| C33 | R5 | negative | Test copy of the DC part with 5 % error injected into `p_loss_cu`; run C9 | closure check fails (the test asserts the failure and the deviation > 0.5 %) |
| C34 | R6 | negative | DC unpowered (0 V, locked) | `efficiency` = 0 and finite, `speed` = 0, no NaN in any signal |
| C35 | R10 | negative | 3ph rotor locked (`inertia` 1e3), first 20 ms | `slip` = 1 within 1e-6, `efficiency` = 0 and finite, no NaN |
| C36 | R15 | negative | Stepper, load torque 3 x holding torque, 20 full steps | rotor loses steps: `steps` < 19 at the end (limit check), no engine error |

## Required tests

- `mot014_c01` ... `mot014_c36` in `crates/lohuwika-cli/tests/motors.rs` (long ones with class `speed_medium`)
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances are not loosened; wrong reference values lead to a decision, not an edit.
