# 388 - Summary

- Result: `generic_servo_hobby` with more power at the shaft than from the supply stops before the run with E1472, limit `supply_power_covers_t_stall_times_speed_max`.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `a942fa88`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | the rule uses `v_min_operate`, not the supply voltage | a bound is a constant; the servo moves from this voltage on |

## Tests

`t388_c1_more_power_at_the_shaft_than_from_the_supply` fails with the old part (exit 0, no message). `t388_c2_power_just_enough`: values just inside. The example of `docs/parts/servo.md` gives the same bytes as before. The part has no presets.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `a942fa88` (Linux, local; one batch with 385, 386, 387, 388) | 4610 passed, 4 failed (browser), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52937338573 at `a942fa88` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

A servo that keeps the rule at its supply voltage but not at `v_min_operate` is refused too; it needs a fitting `v_min_operate`.

## Test changes

- TC-388-1: other values of the servo with little heat.
- TC-388-2: three runs at a limit get a fitting second parameter.
