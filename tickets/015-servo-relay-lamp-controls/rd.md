# 015 - Servo, relay, lamps, LED, push button, potentiometer

- Status: blocked
- Difficulty: hard (7 parts, state machines with 1 ns edges, seeded bounce, thermal lamp; each with analytic checks)
- Task: LIB-05
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/015-servo-relay-lamp-controls
- Merge into: dev
- Needs: LoHuWiKa#011: loads, state machines, noise on `dev`; LoHuWiKa#012: drives and measurement files on `dev`
- Related: LoHuWiKa#013 (fits these parts), LoHuWiKa#014 (motors)
- Decision: none
- Version impact: Y

## Goal

Actuators (hobby servo, relay) and lighting/controls (LED, LED strip,
incandescent bulb, push button, potentiometer) as customisable generic parts
that can model real devices and be compared with measurements. All states,
currents and powers are probes; user inputs (pulse, button, wiper position,
load torque) are drives (LoHuWiKa#012).

## Requirements

Common to all parts:

- R1: Part ids: `generic_servo_hobby`, `generic_relay`, `generic_led` (exists,
  extended), `generic_led_strip` (exists, extended), `generic_lamp_incandescent`,
  `generic_button_push`, `generic_potentiometer`. No vendor model, no copied
  datasheet data; `quality = "draft"`, `kind = "estimate"` or `"textbook"`.
  `lohuwika-libcheck check --deny-warnings library/` passes. Description lists
  what is not modelled.
- R2: Every constant is a `[[parameters]]` entry with unit, `default`, `min`,
  `max` where sensible, all adjustable. Existing reference tests of LED and
  strip pass unchanged.
- R3: Probes are `[[model.signals]]` (columns `s(<instance>.<name>)`, exact
  names below). Power into the part is positive.

`generic_servo_hobby`: pins `vcc`, `gnd`, `sig`.

- R4: Parameters: `pulse_min` (1 ms), `pulse_max` (2 ms), `angle_range` (180 deg),
  `speed_max` (deg/s, 300), `kp` (1/s, 20), `deadband` (deg, 0.5), `t_stall` (N*m,
  0.2), `inertia`, `i_idle` (10 mA), `i_move_max` (500 mA at full speed), `i_stall`
  (1 A at `t_stall`), `pulse_valid_min` (0.5 ms), `pulse_valid_max` (2.5 ms),
  `v_min_operate` (4 V).
- R5: Width of each `sig` pulse (rising to falling edge, threshold 1.6 V hysteresis
  1.4 / 1.8 V) gives the target angle
  `(w - pulse_min) / (pulse_max - pulse_min) * angle_range`, clamped to
  `[0, angle_range]`. Pulses outside `[pulse_valid_min, pulse_valid_max]` are
  ignored (`pulse_valid` = 0, target unchanged). Below `v_min_operate` the
  servo does not move.
- R6: Motion: `speed = clamp(kp * error, +-speed_max)`, no motion inside
  `deadband`. Drive `load_torque` (N*m, default 0, +-5): when it exceeds `t_stall`
  the angle leaves the target (state stalled).
- R7: Supply current: `i_idle` plus moving share `i_move_max * |speed| / speed_max`
  plus stall share `i_stall * min(1, |torque| / t_stall)`.
- R8: Signals: `pulse_width`, `pulse_valid`, `angle_target`, `angle`, `speed`, `error`
  (deg, rad where noted in file), `torque`, `state` (0 holding, 1 moving, 2 stalled,
  3 unpowered), `i_supply`, `p_supply`.

`generic_relay`: pins `coil_p`, `coil_n`, `com`, `no`, `nc`.

- R9: Parameters: `r_coil` (Ohm), `l_coil` (H), `v_pull_in` (V), `v_drop_out` (V),
  `t_operate` (ms), `t_release` (ms), `r_on` (20 mOhm), `r_off` (1 GOhm),
  `i_contact_max` (A), `bounce_time`, `bounce_count`, `seed` (feature `bounce`).
  `v_drop_out` < `v_pull_in` (else E0202 by the part's own range rule, see edge cases).
- R10: Pull-in when coil current `>= v_pull_in / r_coil`; drop-out when it falls
  to `<= v_drop_out / r_coil`. After pull-in the contacts switch after
  `t_operate`; after drop-out after `t_release` (within 1 ns, LoHuWiKa#011). Coil is
  `r_coil` + `l_coil` in series, always (armature position effect not modelled).
- R11: `+bounce`: after each contact switch the contact toggles
  `2 * bounce_count` more times inside `bounce_time` (intervals from `seed`),
  ends in the new state. Same seed same pattern.
- R12: Signals: `coil_current`, `coil_voltage`, `p_coil`, `state` (0 released, 1
  operating, 2 operated, 3 releasing), `contact_closed` (`com`-`no`), `i_contact`,
  `v_contact`, `p_contact`, `contact_overload` (1 while `|i_contact| > i_contact_max`).

`generic_led` (extended to model kind `subcircuit`, diode element inside) and `generic_led_strip`:

- R13: LED: new parameters `v_f` (2.04 V), `i_f` (20 mA), `tc_vf` (-2 mV/K), `r_th`
  (K/W), `droop` (1/K, 0.005), feature `datasheet_point` (default off): `i_s` is
  computed so that forward voltage is `v_f` at `i_f` (`i_s = i_f / exp((v_f - i_f*r_series) / (n_ideality*Vt))`,
  Vt at 300 K); feature `thermal` (default off): junction temperature
  `ambient_temp + p_el * r_th`, `v_f` shifted by `tc_vf`. Signals `v_f_now`, `i_f_now`,
  `p_el`, `light_rel` (= `i_f_now / i_f * (1 - droop*(temp_junction - 25))`, no
  droop term without `thermal`), `temp_junction`. Defaults: old behaviour, old test passes.
- R14: Strip: drive `dim` (0..1, default 1) scales current. Signals `i_total`,
  `p_total`, `p_led`, `p_rail`, `v_end` (voltage at the far segment), `v_drop_rail`.

`generic_lamp_incandescent`: pins `a`, `b`.

- R15: Parameters `v_rated` (12 V), `p_rated` (21 W), `cold_ratio` (R_hot/R_cold at 293 K, default 12, 8 .. 16),
  `c_th` (J/K, 0.05), `t_ambient` (293 K via drive `ambient_temp`, degC). Tungsten law
  `R(T) = R_cold * (T / 293)^1.2`; `R_cold` from rated hot resistance and
  `cold_ratio`; radiated loss `p_rated * (T^4 - Ta^4) / (T_r^4 - Ta^4)`, `T_r =
  293 * cold_ratio^(1/1.2)`.
- R16: Signals `temp_filament` (K), `resistance`, `current`, `power`, `p_rad`.

`generic_button_push`: pins `a`, `b`.

- R17: Drive `pressed` (0..1, default 0). Closes at `pressed >= 0.6`, opens at
  `<= 0.4`. Parameters `r_on` (20 mOhm), `r_off` (1 GOhm), `normally_closed`
  (boolean, default false), feature `bounce` (`bounce_time` 1 ms, `bounce_count`
  3, `seed`): as R11. Signals `contact_closed`, `i_contact`, `v_contact`, `p_contact`,
  `n_transitions` (count since start).

`generic_potentiometer`: pins `a`, `w`, `b`.

- R18: Drive `position` (0..1, default 0.5; 0 = wiper at `a`). Parameters `r_total`
  (10 kOhm), `r_end` (end resistance, 5 Ohm), `r_wiper` (series in wiper, 100 Ohm),
  `taper` (enum `linear`, `log_audio`, `log_reverse`), `p_rated` (W, 0.25).
  Fraction `f`: linear `x`; `log_audio` `(10^(2x) - 1) / 99`; `log_reverse`
  `1 - f_audio(1 - x)`. `R_aw = r_total*f + r_end`, `R_wb = r_total*(1-f) + r_end`.
- R19: Signals `r_aw`, `r_wb`, `i_wiper`, `v_wiper` (to `b`), `p_total`, `overpower`
  (1 while `p_total > p_rated`).

## Edge cases and errors

No new codes; engine codes of LoHuWiKa#010-012 (E0202, E0203, E0267, W0260).

- Relay `v_drop_out >= v_pull_in` on an instance: E0202 (the part declares
  `v_drop_out` `max` through an expression-free default and the instance check is done by an
  `assert`-style signal; if not expressible, a library-test negative with the exact text is
  enough: record the choice in `PROGRESS.md`).
- Servo pulse of 0.2 ms: ignored, `pulse_valid` 0.
- Potentiometer `position` 1.5: clamped to 1, `W0260`.
- Button `pressed` stuck between 0.4 and 0.6: state unchanged (hysteresis).
- Relay coil unpowered at start: released, contacts per `nc`.

## Affected areas

- `library/parts/loads/` or new `library/parts/actuators/`, `library/parts/controls/`: new part files
  (one per part), CSV data if needed.
- `library/parts/generic_led.toml`: model kind change (`primitive` to `subcircuit`).
- `library/docs/CATALOG_PLAN.md`: add servo, relay (replaces `generic_relay_coil`), button, potentiometer.
- `CHANGELOG.md`, `docs/TASKS.md` row LIB-05.

## Out of scope

- Brushless/hub motors (LoHuWiKa#017), DC servo with internal motor model (internal control loop is first-order here).
- RGB LED protocols (exist), solenoid, heater, pump.
- Optics beyond relative light output.

## Decisions and assumptions

- 2026-12-03: servo position loop is a first-order rate-limited model, not a full DC-motor plus gearbox (assumed; fits typical measurable data: travel time, stall current).
- 2026-12-03: relay id `generic_relay` (coil plus contacts) instead of `generic_relay_coil` of CATALOG_PLAN (assumed).
- 2026-12-03: LED becomes `subcircuit` so it can have signals (primitive parts cannot) (assumed; old pins and test unchanged).
- 2026-12-03: audio taper law `(10^(2x)-1)/99` is a common textbook form, chosen here (assumed).
- 2026-12-21: C11: speed is proportional below 15 deg error (`kp` 20/s), so the full travel takes 0.72 s; 90 % lies in the rate-limited part.
- 2026-12-21: C42: 24 V on 10 kOhm is only 58 mW; 60 V gives 0.36 W > `p_rated` 0.25 W.
