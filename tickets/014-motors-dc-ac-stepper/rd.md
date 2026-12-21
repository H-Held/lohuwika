# 014 - Motors: DC, AC (symmetric and asymmetric), stepper

- Status: blocked
- Difficulty: hard (4 electromechanical models checked against analytic solutions, many probes; no engine change)
- Task: LIB-05
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/014-motors-dc-ac-stepper
- Merge into: dev
- Needs: LoHuWiKa#011: loads, state machines, noise on `dev`; LoHuWiKa#012: drives and measurement files on `dev`
- Related: LoHuWiKa#013 (fits these parts), LoHuWiKa#017 (generator mode of DC/BLDC/hub), LoHuWiKa#015 (servo uses a DC motor)
- Decision: none
- Version impact: Y

## Goal

Henry wants motors that model real devices and can be compared with
measurements. Parts: brushed DC motor, AC induction motor symmetric (3-phase)
and asymmetric (single-phase with auxiliary winding and capacitor), stepper
motor. Every parameter adjustable per instance, every state, current and power
a probe, shaft load driven by a stimulus (LoHuWiKa#012).

## Requirements

Common to all parts:

- R1: Part ids `generic_motor_dc` (exists, extended), `generic_motor_ac_3ph`,
  `generic_motor_ac_1ph`, `generic_motor_stepper` (exists, extended). No
  vendor model, no copied datasheet data; `quality = "draft"`,
  `[part.source] kind = "textbook"`. `lohuwika-libcheck check --deny-warnings library/`
  passes. The description lists what is not modelled.
- R2: Every physical constant is a `[[parameters]]` entry with unit, `default`,
  `min`, and `tolerance` where meaningful. All are `adjustable`.
- R3: Shaft load: drive `load_torque` (N*m, default 0, min -100, max 100) adds
  to the constant parameter `t_load`. Positive resists forward rotation.
- R4: Probes are `[[model.signals]]` (columns `s(<instance>.<name>)`, exact
  names below). Sign: power into the motor terminals is positive.
- R5: Energy closure in steady state (derivatives zero):
  `p_el = p_loss_cu + p_loss_fric + p_loss_extra + p_mech` within 0.5 %
  of `|p_el|` (DC, stepper) and within 1 % (AC). In transients the closure
  includes `d(E_magnetic + E_kinetic)/dt`; tested only in steady state.

Part `generic_motor_dc`:

- R6: Signals: `speed` (rad/s), `rpm`, `angle` (rad), `i_arm` (A), `v_emf` (V),
  `torque_el`, `torque_load` (N*m), `p_el`, `p_mech`, `p_loss_cu`, `p_loss_fric`,
  `p_loss_extra` (W), `efficiency` (%, 0 when `|p_el| < 1e-9 W`), `temp_winding` (degC, feature `thermal`).
  `p_mech = torque_load * speed`.
- R7: Features (default off): `brush_drop` (parameter `v_brush`, V per brush
  pair, default 0.5 V, sign follows current, in `p_loss_extra`), `coulomb_friction`
  (parameter `t_coulomb`, N*m, default 0.001; torque `t_coulomb * tanh(speed / 0.5)`),
  `thermal` (winding resistance `r_winding * (1 + tc_cu * (temp_winding - 20))`,
  `tc_cu` default 0.0039 1/K, `r_th` K/W, `c_th` J/K, ambient from drive
  `ambient_temp` default 20 degC). Defaults keep current results: the two
  existing reference tests pass unchanged.
- R8: Analytic checks: steady speed `omega = (V - R*T_L/k_t) / (k_e + R*b/k_t)`;
  mechanical time constant `tau_m = J*R / (k_t*k_e + R*b)` (L negligible);
  stall current `V/R`.

Part `generic_motor_ac_3ph` (symmetric):

- R9: Pins `u`, `v`, `w` (floating star point, `+delta` feature connects the
  windings in delta, parameters stay per winding). Stationary two-axis model
  with parameters `r_s`, `r_r` (Ohm), `l_ls`, `l_lr`, `l_m` (H), `pole_pairs`,
  `inertia`, `friction`, `t_load`.
- R10: Signals: `speed`, `rpm`, `slip`, `angle`, `torque_el`, `torque_load`,
  `i_u`, `i_v`, `i_w`, `psi_sa`, `psi_sb`, `psi_ra`, `psi_rb` (Wb), `p_el`, `p_mech`,
  `p_loss_cu_s`, `p_loss_cu_r`, `p_loss_fric`, `efficiency`.
- R11: Reference (equivalent circuit, per phase, `V_ph` = line voltage / sqrt(3)):
  `T(s) = 3 * |I_r|^2 * (R_r/s) / w_sync`, `w_sync = 2*pi*f / pole_pairs`,
  `I_r` from `Z = R_s + j*X_ls + (j*X_m || (R_r/s + j*X_lr))`.
  Test machine: 400 V line, 50 Hz, `pole_pairs` 2, `R_s` 1.0, `R_r` 0.8,
  `X_ls` = `X_lr` = 1.5, `X_m` 40 Ohm (at 50 Hz), `friction` 1e-4, inertia 0.02.

Part `generic_motor_ac_1ph` (asymmetric):

- R12: Pins `m1`, `m2` (main winding), `a1`, `a2` (auxiliary winding, spatially
  90 degrees). Parameters as the 3-phase part plus `r_aux`, `l_aux`, `turns_ratio`
  (aux to main effective turns, default 1.4, min 0.1, max 5). Capacitor is an
  external part (not inside). Same signals with `i_main`, `i_aux` instead of
  `i_u..w`, plus `p_el_main`, `p_el_aux`.
- R13: Reference checks: (a) symmetric case (`turns_ratio` 1, aux equal main,
  aux fed 90 degrees late) equals the 2-phase result of R11 with factor 2
  instead of 3; (b) torque ripple at 2*f for `turns_ratio` 1.4 with capacitor
  fed from one phase; (c) main winding alone: mean torque at standstill ~ 0.

Part `generic_motor_stepper`:

- R14: Existing model extended with signals `angle`, `angle_deg`, `speed`,
  `steps` (= `angle` / full-step angle), `torque_el`, `torque_load`, `i_a`, `i_b`,
  `p_el`, `p_mech`, `p_loss_cu`, and feature `detent` (parameter `t_detent`,
  N*m, default 0.01; torque `-t_detent * sin(4 * N_r * angle)`). Existing
  tests pass unchanged.
- R15: Reference: static torque `k_m * I * sin(N_r * angle_err)`, `N_r` =
  `steps_per_rev` / 4; after 20 full steps driven by ideal currents the angle
  is `20 * 360 / steps_per_rev` degrees.

## Edge cases and errors

No new codes; existing validator and engine codes (E0033, E0050, E0060, E0202 from LoHuWiKa#010).

- Parameter below `min` or above `max` on an instance: E0202.
- `+nothing` feature: E0203. `drive` unknown: E0267.
- `turns_ratio` 0: E0202 (min 0.1).
- Reverse rotation (negative speed) works; `efficiency` stays finite.

## Affected areas

- `library/parts/loads/generic_motor_dc.toml`, `generic_motor_stepper.toml` (extend; keep old tests).
- `library/parts/loads/generic_motor_ac_3ph.toml`, `generic_motor_ac_1ph.toml` (new), CSV data if needed under `library/parts/loads/data/`.
- `library/docs/CATALOG_PLAN.md`: add `generic_motor_ac_1ph` (not listed there).
- `CHANGELOG.md`, `docs/TASKS.md` row LIB-05 (progress note).

## Out of scope

- Generator mode, regeneration, BLDC and hub motors (LoHuWiKa#017).
- Power electronics around the motor, saturation of AC machines, skin effect.
- Servo (LoHuWiKa#015).

## Decisions and assumptions

- 2026-12-03: Henry confirmed: AC symmetric = 3-phase induction motor,
  asymmetric = single-phase induction motor with unequal main and auxiliary
  winding and capacitor.
- 2026-12-03: "symmetric AC motor" = 3-phase induction motor with symmetric windings; "asymmetric" = single-phase induction motor with unequal main and auxiliary winding (capacitor-run/start) (assumed; Henry did not define it, confirm).
- 2026-12-03: induction machines only; synchronous AC motors are not asked for (assumed). PMSM stays in LIB-05 backlog.
- 2026-12-03: test machine values are round textbook-style numbers chosen here, not from a datasheet.
- 2026-12-21: C19 loads after run-up: standstill torque of the test machine is 64 N*m, T(0.15) is 105 N*m.
- 2026-12-21: `i_u`, `i_v`, `i_w` are terminal currents, also with `+delta` (assumed); C22 already reads them so.
