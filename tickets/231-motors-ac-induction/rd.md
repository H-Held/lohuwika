# 231 - AC motors: 3-phase and single-phase induction machine

- Status: in-progress
- Difficulty: hard (two electromechanical models checked against the equivalent circuit)
- Task: LIB-05
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/231-motors-ac-induction
- Merge into: dev
- Needs: 014 (common motor rules and test setup on `dev`)
- Related: 013 (fits these parts), 232
- Decision: none
- Version impact: Y

## Goal

Induction motors, symmetric (3-phase) and asymmetric (single-phase with
auxiliary winding and capacitor), checked against the equivalent circuit.

## Requirements

Split from 014 on 2026-12-21. Numbers of requirements and checks as in 014.
Common rules: R1 to R3 of 014 (generic ids, adjustable parameters, `load_torque` drive), R4 (probes) and R5 (energy closure) hold here too.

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
- R12: Pins `m1`, `m2` (main winding), `a1`, `a2` (auxiliary winding, spatially
  90 degrees). Parameters as the 3-phase part plus `r_aux`, `l_aux`, `turns_ratio`
  (aux to main effective turns, default 1.4, min 0.1, max 5). Capacitor is an
  external part (not inside). Same signals with `i_main`, `i_aux` instead of
  `i_u..w`, plus `p_el_main`, `p_el_aux`.
- R13: Reference checks: (a) symmetric case (`turns_ratio` 1, aux equal main,
  aux fed 90 degrees late) equals the 2-phase result of R11 with factor 2
  instead of 3; (b) torque ripple at 2*f for `turns_ratio` 1.4 with capacitor
  fed from one phase; (c) main winding alone: mean torque at standstill ~ 0.

## Edge cases and errors

- `turns_ratio` 0: E0202 (min 0.1). Reverse rotation works; `efficiency` stays finite. No new codes.

## Affected areas

- `library/parts/loads/generic_motor_ac_3ph.toml`, `generic_motor_ac_1ph.toml` (new), `library/docs/CATALOG_PLAN.md`, `CHANGELOG.md`, `docs/TASKS.md` row LIB-05.

## Out of scope

- Saturation, skin effect, synchronous machines, generator mode (017).

## Decisions and assumptions

- 2026-12-21: split from 014 (Henry: his AI decides which tickets to split).
- 2026-12-03: Henry confirmed: AC symmetric = 3-phase induction motor,
  asymmetric = single-phase induction motor with unequal main and auxiliary
  winding and capacitor.
- 2026-12-03: induction machines only; synchronous AC motors are not asked for (assumed). PMSM stays in LIB-05 backlog.
- 2026-12-03: test machine values are round textbook-style numbers chosen here, not from a datasheet.
- 2026-12-21: C19 loads after run-up: standstill torque of the test machine is 64 N*m, T(0.15) is 105 N*m.
- 2026-12-21: `i_u`, `i_v`, `i_w` are terminal currents, also with `+delta` (assumed); C22 already reads them so.
