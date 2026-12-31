# 388 - Progress

- 2026-12-31: `t388_c1_more_power_at_the_shaft_than_from_the_supply` fails with the old part: exit 0, no message.
- 2026-12-31: Limit in the part file, E1472 before the run. It uses `v_min_operate`: a bound of a limit is a constant and cannot use the supply voltage. So it holds for every voltage at which the servo moves, and a servo that keeps the rule only above `v_min_operate` is refused too.
- 2026-12-31: Example of `docs/parts/servo.md` with default values: same bytes as before, no message. The part has no presets.
- 2026-12-31: `servo::` 27 passed.

## Test changes

- TC-388-1: other values of the servo with little heat. TC-388-2: three runs at a limit get a fitting second parameter.
