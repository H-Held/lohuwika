# 385 - Summary

- Result: `generic_led_strip` with `v_nominal` not above `v_knee` stops before the run with E1472, limit `v_knee_below_v_nominal`.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `a942fa88`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | a limit with constant bounds, as in the servo | it speaks before the run and names both parameters |

## Tests

`ctl385_c01_nominal_voltage_not_above_the_knee` fails with the old part (exit 0, -0.456 A). `ctl385_c02_nominal_voltage_above_the_knee`: accepted values. The strip with default values gives the same bytes as before.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `a942fa88` (Linux, local; one batch with 385, 386, 387, 388) | 4610 passed, 4 failed (browser), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52937338573 at `a942fa88` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

Not checked: other parts with a similar pair of parameters.

## Test changes

- TC-385-1: the run with `v_nominal=1` sets a fitting `v_knee`; the exception of 384 in `strip_rules` is removed.
