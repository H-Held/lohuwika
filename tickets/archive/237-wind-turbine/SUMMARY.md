# 237 - Summary

- Result: library part `generic_wind_turbine`: rotor, gear, generator, features `rectifier` and `power_limit`.
  Docs: [wind-turbine.md](../../../docs/parts/wind-turbine.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/237-wind-turbine/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | every run starts with the new parameter `speed_start` (0 rad/s), also without `uic` and in `.op` | C39 and C42 start from standstill; the operating point would be the steady state otherwise |
| 2026-12-23 | `torque_aero` at `tsr` >= 0.5 is `p_aero / w`; below, a straight line to `cq_start`; `cp` is `p_aero` over the power of the wind at every `tsr` | the formula of R18 for `cp` does not fit its own torque below 0.5; so `p_aero = 0.5 * rho * A * v^3 * cp` holds everywhere |
| 2026-12-23 | with `power_limit` `cp` is the value that the limited rotor uses | same relation; `torque_wind` shows the torque without the limit |
| 2026-12-23 | the limit takes torque from the rotor, `p_rated / w` stays | R18 caps `p_aero`; pitch control is out of scope |
| 2026-12-23 | friction and inertia are at the rotor, the gear has no loss | the ticket names no side; with `gear_ratio` 1 there is no difference |
| 2026-12-23 | `p_gen_elec` is the power at the terminals, `p_loss_gen` includes the rectifier | needed for the balance of C40 |
| 2026-12-23 | without wind the torque is 0 and `tsr` counts with 1 mm/s | no division by 0; no drag, as the ticket has none |
| 2026-12-23 | rectifier: 1 MS above `v_diode`, 1 nS below | ideal diode as in R18; the leakage stays below the 1 uA of C46 up to 1000 V |
| 2026-12-23 | energy on a node with 1 V = 1e9 J | a slow quantity must not limit the step |
| 2026-12-23 | kind `subcircuit` without a state machine | no threshold needs an exact time; a state machine would force the general solver |
| 2026-12-23 | tests in `tests/wind.rs`, data in `tests/data/wind/`, not in `sources.rs` and `data/sources/` | 016 and 236 use those; no merge conflicts |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test wind` (all checks; C3 is `speed_medium`: 64 runs, median 5.4 s) | 15 passed; 0 failed |
| 64 runs by a script: loads of 0.01 Ohm to 1 MOhm, strong, weak, random and stepped wind, both features, light and large rotor | no error, no warning, each below 1.5 s |
| `lohuwika library-test library/` | 67 passed, 0 failed, 0 parts skipped, 0 parts without test |
| `lohuwika-libcheck check --deny-warnings library/` | 45 files: 0 errors, 0 warnings |
| `cargo test --release -p lohuwika-cli` for `library_parts`, `loads`, `stimulus`, `part_limits`, `state_machines`, `test_pairs`, `docs_commands`, `site`, `package`, `differential` | 173 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` | 320 passed; 0 failed; 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run after the merge of `dev` | 3098 passed 0 failed 17 ignored (batch of 233 237 288 101) |

## Test changes

None.

## Not verified, open points

- With the values of the ticket the friction takes more power than the load: 136 W of 160 W at 8 m/s and 50 Ohm. `friction`
  0.01 is kept because R17 names it.
- With the default values the speed settles only after minutes (load 50 Ohm). C39 holds at 300 s.
- A `lambda_width` below `lambda_opt - 0.5` gives a rotor that does not start. The description says it; there is no error.
- A battery without `rectifier` drives the generator as a motor. `e_out_wh` then falls.
- C1 asks for 8 ids of the sources; this ticket adds one of them. It has no CSV file.
- The unit list has no kg/m^3 and Wh. Those values have the unit `1`, the description says it.
- `library_parts.rs` lists the folders in `parts_by_kind` by name. `parts/sources` is checked by
  `library_reference_tests` only. Not changed here.
- The line `parts/sources/*.toml` in `library/library.toml` is the same as in 016.
- Not run here: `cargo deny check` (no new dependency), Windows (only by CI).
