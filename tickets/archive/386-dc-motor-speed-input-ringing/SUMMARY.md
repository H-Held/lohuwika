# 386 - Summary

- Result: `generic_motor_dc` and `generic_motor_bldc_3ph` with `+speed_input`: a speed that is there at time 0 with `uic` gives a large torque in one step only, then -0.0549 N m and -5.49 W in the example.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `a942fa88`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-31 | model, not integration method: `Bspeed` compares the time with 1 ns, which is a breakpoint, and the solver starts there again | no change of the solver, so no other circuit changes |
| 2026-12-31 | `inertia * ddt(shaft_speed)` without a forced capacitor tried and dropped | `ddt()` is integrated as a charge and rings the same way |
| 2026-12-31 | `generic_motor_bldc_3ph` fixed too | it had the same fault (244 rows above 5 N m) |

## Tests

4 tests with `t386` in the name (`generator.rs`). Two of them and `dc_at_every_limit` fail with the old parts; the ramp and the jump during the run were right before and stay so.

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `a942fa88` (Linux, local; one batch with 385, 386, 387, 388) | 4610 passed, 4 failed (browser), 35 ignored |
| `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all --check`, `cargo deny check` | ok |
| CI 52937338573 at `a942fa88` | Linux, Windows, cargo deny: success |

Failed in the full run: only the 4 tests of `lohuwika-layout --test field` that need a browser (they pass in CI).

Size and sign of the torque in the one step of the jump depend on the step and mean nothing. Runs with `+speed_input` have about 20 more rows after time 0.

## Test changes

- TC-386-1: `dc_motor_rules` checks the mechanical energy with `speed_input` too.
