# 237 - Wind turbine with generator

- Status: in-progress
- Difficulty: hard (aerodynamic model, start from standstill, energy closure)
- Task: LIB-06
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/237-wind-turbine
- Merge into: dev
- Needs: 011 (loads on `dev`), 012 (drives on `dev`)
- Related: 013 (fits this part), 016
- Decision: none
- Version impact: Y

## Goal

Small wind turbine: rotor, generator, optional rectifier and power limit.

## Requirements

Split from 016 on 2026-12-21. Numbers of requirements and checks as in 016.
Common rules R1 to R3 of 016 (generic ids, synthetic data, adjustable parameters, sign of current and power) hold here too.

- R17: Parameters `rotor_diameter` (m, 1.5), `air_density` (kg/m3, 1.225), `cp_max` (0.42, max 0.593),
  `lambda_opt` (7), `lambda_width` (7), `cq_start` (0.03, torque coefficient at standstill), `inertia`
  (kg*m2, 2), `gear_ratio` (1), `k_e` (V*s/rad, 0.3), `r_gen` (Ohm, 1), `l_gen` (H, 5 mH),
  `friction` (N*m*s/rad, 0.01). Drive `wind_speed` (m/s, default 8, 0..60).
- R18: `cp(lambda) = max(0, cp_max * (1 - ((lambda - lambda_opt)/lambda_width)^2))`,
  `lambda = omega * R / v`, `p_aero = 0.5 * rho * pi*R^2 * v^3 * cp`, `torque_aero = p_aero/omega`
  for `lambda >= 0.5` and linear to `cq_start * 0.5*rho*pi*R^3*v^2` at standstill. Generator: DC-equivalent
  `v = k_e*omega - R_gen*i - L_gen*di/dt`; feature `rectifier` (default off) adds series ideal diode (`v_diode` 0.8 V).
  Feature `power_limit` (default off): `p_aero` capped at `p_rated`.
- R19: Signals `tsr`, `cp`, `p_aero`, `torque_aero`, `speed_rotor` (rad/s), `rpm`, `p_gen_elec`, `v_out`, `i_out`,
  `p_loss_gen`, `p_friction`, `e_out_wh`.

## Edge cases and errors

- `cp_max` above 0.593 (Betz limit): E0202. Wind speed 0: standstill, `p_aero` = 0. No new codes.

## Affected areas

- `library/parts/sources/generic_wind_turbine.toml` (new), `CHANGELOG.md`, `docs/TASKS.md` row LIB-06.

## Out of scope

- Pitch and yaw control, grid inverter.

## Decisions and assumptions

- 2026-12-21: split from 016 (Henry: his AI decides which tickets to split).
- 2026-12-03: wind turbine uses a parabolic `cp(lambda)`, not a published coefficient set (assumed; simple, fit-friendly).
- 2026-12-21: `lambda_width` 7 instead of 5: with 5, `cp` is 0 up to tip speed ratio 2 and the rotor cannot start (assumed).
- 2026-12-21: C43/C44: with 50 Ohm the load takes under 200 W; 1 Ohm gives about 1.2 kW at 14 m/s.
