# 017 - Motors as generators: DC, BLDC, e-scooter hub motor with regenerative braking

- Status: in-progress
- Difficulty: expert (four-quadrant energy flow, averaged converter, vehicle dynamics, battery coupling, energy closure checks)
- Task: LIB-05, LIB-06
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/017-motor-generator-mode
- Merge into: dev
- Needs: LoHuWiKa#014: DC motor with energy signals on `dev`; LoHuWiKa#016: batteries on `dev`; 235: lab supply on `dev`
- Related: LoHuWiKa#013 (fit hub motor to measured coast-down), LoHuWiKa#012 (profile `urban_scooter_drive`)
- Decision: none
- Version impact: Y

## Goal

Henry wants motor categories (e-scooter/hub motor, DC motor, BLDC motor) to run
as generators that feed power back into a battery or load. Today
`generic_motor_dc` can only be loaded by a constant torque, and
`generic_motor_bldc` has a forward-only driver (the part file says it never
brakes), so neither can generate. This ticket adds a shaft input to the DC
motor, a 3-phase BLDC machine with open phase terminals, and an e-scooter hub
motor with averaged controller, vehicle dynamics and regenerative braking
into a battery.

## Requirements

- R1: `generic_motor_dc` gets drives `shaft_torque` (N*m, default 0, +-100;
  external torque in the direction of rotation) and `shaft_speed` (rad/s,
  default 0, +-5000), and feature `speed_input` (default off): the rotor speed
  is forced to `shaft_speed`. New signals `torque_shaft` (N*m the outside has to
  provide, positive = machine is driven), `p_shaft` (W, = `torque_shaft * speed`),
  `mode` (0 motor, 1 generator, 2 standstill; generator when `p_el < 0` by more than
  1 mW). Old reference tests and the LoHuWiKa#014 checks pass unchanged.
- R2: New part `generic_motor_bldc_3ph`: pins `u`, `v`, `w` (floating star), same
  drives and `speed_input` feature. Parameters `k_e` (V*s/rad, peak phase EMF per
  mechanical rad/s), `r_phase`, `l_phase` (per phase), `pole_pairs`, `inertia`, `friction`,
  `t_load`, `emf_shape` (enum `sine`, `trapezoid`: flat top 120 electrical degrees).
  Signals `speed`, `rpm`, `angle`, `torque_el`, `torque_shaft`, `i_u`, `i_v`, `i_w`, `e_u`,
  `e_v`, `e_w`, `v_ll_uv`, `p_el`, `p_mech`, `p_shaft`, `p_loss_cu`, `p_loss_fric`, `mode`, `efficiency`.
  Torque is `sum(e_x * i_x) / speed`; power balance holds in steady state (R6).
- R3: New part `generic_motor_hub_bldc`: pins `bus_p`, `bus_n`. Averaged controller (no
  switching ripple). Drives `throttle` (-1..1, default 0), `brake` (0..1, default 0),
  `grade` (% slope, -30..30, default 0), `speed_ref_kmh` (0..60, default 0).
  Parameters: motor `k_e` (V*s/rad, 0.6), `r_motor` (Ohm, 0.2), `l_motor` (H, 200 uH),
  `pole_pairs` (15), `wheel_diameter` (m, 0.25),
  `vehicle_mass` (kg incl. rider, 100), `c_rr` (0.01), `cd_a` (m2, 0.5), `air_density`
  (1.225), `eta_conv` (0.97), `i_quiescent` (A, 0.02), `i_motor_max` (A, 20), `i_regen_max`
  (A at motor, 15), `i_bus_charge_max` (A at bus, 8), `v_bus_regen_max` (V, 42), `a_brake_max`
  (m/s2, 2.5), `v_init_kmh` (km/h, 0).
- R4: Hub motor behaviour (direct drive, `omega = v / (wheel_diameter/2)`):
  - Freewheel: with `throttle` = 0 and `brake` = 0 the bridge is off: `i_motor` = 0, `i_bus` = `i_quiescent`.
    Also `i_motor` = 0 while braking without regeneration (feature off, or above `v_bus_regen_max`).
  - Motoring (`throttle` not 0): duty `d = throttle`; `v_motor = d * v_bus`; `i_motor = (v_motor - k_e*omega)/r_motor` (L dynamics included), limited to `i_motor_max`.
  - Regeneration (feature `regeneration`, default on): `brake` requests `F_req = brake * a_brake_max * vehicle_mass`. Motor current command is negative with
    `|i| <= i_regen_max`, bus current `>= -i_bus_charge_max`, regen current 0 above `v_bus_regen_max`.
    Electrical braking force `F_regen = k_e*|i_motor| / (wheel_diameter/2)`. The rest `F_req - F_regen`, if positive, is mechanical (`p_brake_mech`).
  - Bus current `i_bus = (v_motor * i_motor / v_bus) / eta_conv` when motoring, `(v_motor * i_motor / v_bus) * eta_conv` when regenerating, plus `i_quiescent`.
  - `+cruise` feature (default off): PI controller from `speed_ref_kmh` to `throttle` and `brake` (gains `kp_cruise`, `ki_cruise`).
  - Vehicle: `m*dv/dt = F_motor - F_brake_mech - c_rr*m*g*cos(a) - 0.5*rho*cd_a*v^2 - m*g*sin(a)`, `a = atan(grade/100)`.
    Rolling resistance and drag act against the direction of motion (drag `v*|v|`); at
    standstill rolling resistance only holds, up to `c_rr*m*g*cos(a)`.
- R5: Hub signals: `speed_kmh`, `speed_ms`, `rpm`, `distance_m`, `torque_motor`, `i_motor`, `v_motor`,
  `v_emf`, `i_bus`, `p_bus` (W into the part, negative when feeding back), `p_mech_wheel`, `p_loss_cu`,
  `p_loss_conv`, `p_regen` (W fed back, >= 0), `p_brake_mech`, `p_roll`, `p_drag`, `e_regen_wh`, `e_used_wh`,
  `kinetic_energy_j`, `regen_active`, `regen_limited` (1 when the bus or motor limit cuts the regen current).
- R6: Energy closure, every part: steady state within 1 % of `|p_el|`; the hub part over any 60 s window
  `Delta(E_kin) + Delta(E_pot) = E_bus_in - E_cu - E_conv - E_roll - E_drag - E_brake_mech - E_quiescent`
  (`Delta E_pot = m*g*sin(a)*Delta distance`) within 2 % of the largest of `|Delta E_kin|`,
  `|Delta E_pot|` and `|E_bus_in|`.
- R7: Generator operation with a passive load: DC machine and 3-phase BLDC driven at constant speed feed a
  resistor and, for BLDC, a 6-diode bridge (`generic_diode`) plus load or a battery from LoHuWiKa#016.
- R8: Regeneration into a battery respects the battery's type limits: with `i_bus_charge_max` above the
  battery's `i_charge_max_c * C * cells_parallel`, the battery signal `charge_violation` becomes 1 (visible,
  not hidden by the hub part).
- R9: Coast-down: with `throttle` 0 and `brake` 0 the speed decays only by rolling resistance, drag and
  controller quiescent drain (no electrical braking), analytic solution in `reference.json`.

## Edge cases and errors

No new codes; engine codes of LoHuWiKa#010-012 (E0202, E0203, E0267, W0260).

- `throttle` and `brake` both > 0: `brake` wins, `throttle` is ignored; signal `regen_active` shows it.
- `v_bus` below 1 V (battery empty or unconnected): controller off, `i_bus` = 0, coasting.
- `wheel_diameter` 0 or `vehicle_mass` 0: E0202.
- `speed_input` with `inertia` equations: speed is forced, torque signals still computed; negative speed works.
- No division by zero at standstill: `efficiency` and `torque_shaft` stay finite.

## Affected areas

- `library/parts/loads/generic_motor_dc.toml` (feature + drives + signals), `generic_motor_bldc_3ph.toml`, `generic_motor_hub_bldc.toml` (new).
- `library/docs/CATALOG_PLAN.md`: `generic_generator_hub_bldc` is covered by the hub part with `regeneration`; add `generic_motor_bldc_3ph`.
- `CHANGELOG.md`, `docs/TASKS.md` rows LIB-05, LIB-06.

## Out of scope

- Switching converter model, inverter, Hall sensors, field-oriented control.
- Supercapacitor storage, mains-connected drives.
- Thermal model of the hub motor beyond `p_loss_cu`.

## Decisions and assumptions

- 2026-12-03: hub controller is averaged, not a switching inverter (assumed; speed and ripple not needed for energy questions).
- 2026-12-03: `generic_motor_bldc` (fan driver) stays unchanged; generator-capable BLDC is a new part `generic_motor_bldc_3ph` (assumed, because the fan part is forward-only by design).
- 2026-12-03: vehicle model is 1D (flat or constant slope), no tyre slip (assumed).
- 2026-12-21: R4 freewheel added: the motor formula at `throttle` 0 braked electrically, against R9.
- 2026-12-21: defaults of `k_e`, `r_motor`, `l_motor`, `pole_pairs` set so that 36 V reaches about 27 km/h (assumed).
- 2026-12-21: C30 at 5 %: at 10 % the force (about 108 N) exceeds `k_e*i_motor_max/radius` = 96 N.
- 2026-12-21: C31: load and copper drop grow with the wheel: 5.57 / 3.63 m/s = 1.53, not 1.6.
- 2026-12-21: C32: a 5 % copper loss error is below 0.5 % of the braking energy (about 1.4 kJ); doubling gives about 5 %.
