# 385 - Progress

- 2026-12-31: `ctl385_c01_nominal_voltage_not_above_the_knee` fails with the old part: exit 0 and -0.456 A with `v_nominal=1`.
- 2026-12-31: limit `v_knee_below_v_nominal` in the part file; the run stops with E1472. Same way as `pulse_min_below_pulse_max` of the servo.
- 2026-12-31: `led_lamp_pot::` 29 passed.

## Test changes

- TC-385-1: `ctl234_c03_every_limit_of_every_parameter_and_drive` sets a fitting `v_knee`; the exception of 384 in `strip_rules` is removed.
