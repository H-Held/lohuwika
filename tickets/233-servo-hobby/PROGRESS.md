# 233 - Progress

Updated: 2026-12-23 06:29 UTC

## State

Done: part, tests, docs. Library part `generic_servo_hobby`. Docs: [servo.md](../../docs/parts/servo.md). Not committed.

## Next step

Review, full test run, merge.

## Decisions and assumptions

| When | What | Why |
|---|---|---|
| 2026-12-23 | part in `parts/actuators/`, tests in `tests/servo.rs`, data in `tests/data/servo/`, not in `controls.rs` and `data/controls/` | 234 and 015 do the same; no merge conflicts |
| 2026-12-23 | one state machine decodes the pulse and follows the motion; `state`, `pulse_width`, `pulse_valid` and `angle_target` are its columns | a part has one machine; every threshold is an input, so its time is exact and the solver does not chatter |
| 2026-12-23 | positive `load_torque` pushes towards 0 deg | the ticket gives no sign; the same rule as `generic_motor_dc`: positive resists the forward direction |
| 2026-12-23 | a stalled servo is turned by the load: `inertia * dw/dt = load - t_stall * (1 + w / speed_max)`, up to an end stop at 0 or `angle_range` | R6 says the angle leaves the target but not how; this gives `inertia` (R4) a use and ends in a rest |
| 2026-12-23 | the share `i_move_max` counts only in state 1 | C14 allows only `i_idle + i_stall` in state 2, also while the shaft turns |
| 2026-12-23 | `torque` is the torque of the servo, limited to `t_stall`; the holding servo draws current for it | R7 without a condition on the motion |
| 2026-12-23 | unpowered: gears hold the shaft, pulses are not read, `pulse_valid` is 0, current is `i_idle * v / v_min_operate` | C9 wants an unchanged angle; a current source at 0 V would feed the supply |
| 2026-12-23 | new parameters `angle_start` (0 deg), `t_restart` (10 ms), `v_supply_hysteresis` (0.1 V), `v_threshold`, `v_hysteresis`, `r_sig` (100 kOhm) | R2: constants are parameters; `t_restart` keeps a weak supply from switching the state without end (E0234) |
| 2026-12-23 | motion starts at an error of `deadband` and ends at 0.999 times of it | a small hysteresis; nothing starts inside of the deadband |
| 2026-12-23 | `pulse_min` below `pulse_max` and the same for the valid range are `[[limits]]` with constant bounds: E1472 | as in 015; no new code |
| 2026-12-23 | `p_mech` and `p_loss` are additional signals | they state the power balance `p_supply = p_mech + p_loss` |
| 2026-12-23 | `inertia` 1e-4 kg*m^2 and all other values are assumed | the ticket gives no number for `inertia`; no data sheet was used |

## Rejected approaches

- Pulse decoding in states of its own: `state` may only take 0 to 3 (C46). The edges are transitions of a state to itself.
- Inertia in the normal motion: the ticket decides on a first-order model with limited speed.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test servo` (all checks; C3 is `speed_medium`: 42 runs, median 8.0 s on a busy machine) | 22 passed; 0 failed |
| `lohuwika library-test library/` | 67 passed, 0 failed, 0 parts skipped, 0 parts without test |
| `lohuwika-libcheck check --deny-warnings library/` | 45 files: 0 errors, 0 warnings |
| `cargo test --release -p lohuwika-cli` for `library_parts`, `loads`, `stimulus`, `part_limits`, `state_machines`, `test_pairs`, `docs_commands`, `site`, `package`, `differential` | 173 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` | 320 passed; 0 failed; 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run after the merge of `dev` | not yet |

## Test changes

None.

## Open problems

- The solver error in the angle is that of `reltol`; the reference values are met within 0.01 deg.
- C1 asks for 7 ids of 015; this ticket adds one of them.
- C6 has the text `.probe: expected v(net) or i(name)`: `.probe` knows no `s(...)` at all, as in 015.
- C46 uses 500 pulses with a load of +-0.25 N*m; the states 0 to 2 occur there. State 3 has its own tests.
- The unit list has no deg and deg/s. Those parameters have the unit `1`, the description says it.
- With `i_move_max` or `i_stall` far too small for `t_stall` and `speed_max` the part gives more power than it takes
  (`p_loss` negative). The description says it; there is no check.
- `library_parts.rs` lists the folders in `parts_by_kind` by name. `parts/actuators` is checked by
  `library_reference_tests` only, as `parts/controls`. Not changed here.
- Not run here: `cargo deny check` (no new dependency), Windows (only by CI).
