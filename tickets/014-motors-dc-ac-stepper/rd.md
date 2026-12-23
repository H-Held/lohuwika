# 014 - DC motor and common motor rules

- Status: in-progress
- Difficulty: hard (electromechanical model checked against analytic solutions, common motor rules)
- Task: LIB-05
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/014-motors-dc-ac-stepper
- Merge into: dev
- Needs: LoHuWiKa#011: loads and curves on `dev`; LoHuWiKa#012: drives and measurement files on `dev`
- Related: LoHuWiKa#013 (fits these parts), LoHuWiKa#017 (generator mode of DC/BLDC/hub), LoHuWiKa#015 (servo uses a DC motor)
- Decision: none
- Version impact: Y

## Goal

Henry wants motors that model real devices and can be compared with
measurements. This ticket: brushed DC motor and the rules common to all motors. AC motors:
231, stepper: 232. Every parameter adjustable per instance, every state, current and power
a probe, shaft load driven by a stimulus (LoHuWiKa#012).

## Requirements

Common to all parts:

- R1: Part ids `generic_motor_dc` (exists, extended); 231: `generic_motor_ac_3ph`,
  `generic_motor_ac_1ph`; 232: `generic_motor_stepper` (exists, extended). No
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

## Edge cases and errors

No new codes; existing validator and engine codes (E0033, E0050, E0060, E0202 from LoHuWiKa#010).

- Parameter below `min` or above `max` on an instance: E0202.
- `+nothing` feature: E0203. `drive` unknown: E0267.
- Reverse rotation (negative speed) works; `efficiency` stays finite.

## Affected areas

- `library/parts/loads/generic_motor_dc.toml` (extend; keep old tests).
- `CHANGELOG.md`, `docs/TASKS.md` row LIB-05 (progress note).

## Out of scope

- Generator mode, regeneration, BLDC and hub motors (LoHuWiKa#017).
- AC motors (231), stepper (232), power electronics around the motor.
- Servo (LoHuWiKa#015).

## Decisions and assumptions

- 2026-12-21: split (Henry: his AI decides which tickets to split). AC motors: 231. Stepper: 232. Reason: 017 needs only the DC motor.
