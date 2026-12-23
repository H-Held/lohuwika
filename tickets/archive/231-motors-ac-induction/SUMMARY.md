# 231 - Summary

- Result: new parts `generic_motor_ac_3ph` (star or `+delta`) and `generic_motor_ac_1ph` (main and auxiliary winding, capacitor
  outside), two-axis models with all signals of the ticket. Docs:
  [induction-motors.md](../../../docs/parts/induction-motors.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/231-motors-ac-induction/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | new parameter `f_line` (50 Hz), only for the signal `slip` | a part does not know the supply frequency |
| 2026-12-23 | drive `load_torque` of the 3-phase part +-1000 N*m, not +-100 (R3 of 014) | C19 needs 105 N*m |
| 2026-12-23 | states: stator currents and rotor flux linkages | no loop or cut of inductors only; the reference uses other states |
| 2026-12-23 | flux signals without `unit` | the part format does not know Wb |
| 2026-12-23 | C35 locks the rotor with 1e6 kg*m^2, not 1e3; limit 1e-6 unchanged | with 1e3 the starting torque alone gives 1.1e-5 after 20 ms |
| 2026-12-23 | C22 starts at 150 rad/s | on two phases the motor has no starting torque, the mean would be 0 |
| 2026-12-23 | `l_aux` is the leakage inductance with the real turns; also signals `i_sa`, `i_sb`, `i_ra`, `i_rb` | the ticket leaves it open |
| 2026-12-23 | tests in `motor_induction.rs`, references in `data/motor_induction/` | 232 runs at the same time |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test motor_induction` (C1, C3, C7, C18 to C27, C32, C35, reverse rotation, two transients against an own Runge-Kutta run) | 18 passed; 0 failed |
| `lohuwika library-test library` | 116 passed, 0 failed; 5 of them new |
| `lohuwika-libcheck check --deny-warnings library/` | 57 files: 0 errors, 0 warnings |
| `--test library_parts --test motors --test docs_commands --test test_pairs` | 39, 22, 7, 3 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` | 0 failed, 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run after the merge of `dev` | 3189 passed 0 failed 17 ignored (batch of 296 291 292 231 232) |

## Test changes

None.

## Not verified, open points

- Checked against the equivalent circuit and an own Runge-Kutta run, not against a measured motor. The default values are
  round estimates.
- The first row of a run with `uic` has 0 in every signal, also `slip`. C35 leaves this row out.
- An operating point is a motor at direct voltage: start with `uic`. Documented.
- The load is active: above the breakdown torque it turns the motor backwards (C20).
- `cargo deny` was not run; there is no new dependency. Windows: only by CI.
