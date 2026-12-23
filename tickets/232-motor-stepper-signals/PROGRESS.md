# 232 - Progress

Updated: 2026-12-23 07:55 UTC

## State

Done in the worktree: part, tests, reference script, docs. Not committed; the coordinator reviews, commits and pushes.

## Next step

Full test run after the merge of `dev`.

## Decisions and assumptions

- 2026-12-23: tests in `tests/motor_stepper.rs`, references in `tests/data/motor_stepper/`, not in `motors.rs` and
  `data/motors/reference.py`. Reason: 231 runs at the same time; no merge conflicts.
- 2026-12-23: C28 runs with `friction=2e-3`. With ideal currents friction is the only damping. With the default 1e-4 the
  rotor resonates at 50 steps/s and loses steps; an own Runge-Kutta run of the equations does the same. The
  ticket names no friction. It is documented in the part and in `docs/api/library.md`.
- 2026-12-23: C30 compares the default with `-detent` exactly, and with version 0.1.0 within 1e-8 of the largest value. Every
  signal is one more unknown of the solver and changes the rounding, up to 1.3e-9 here. Without signals and drive the
  results are equal in every digit.
- 2026-12-23: `torque_el` is the torque of the phases only. The detent torque has its own signal `torque_detent`.
- 2026-12-23: additional signals `p_loss_fric` (R5 needs it), `torque_detent`, `rpm`. No `p_loss_extra`: there is no such loss.
- 2026-12-23: `t_load` is limited to +-100 N*m, as the drive. With 1e4 N*m the free rotor reaches 2e6 rad/s in 1 ms, a run
  of 50 s.
- 2026-12-23: `angle_deg` has the unit `1`: the part format has no degree. A new unit is a change of the format.
- 2026-12-23: tolerance on `r_phase` and `t_detent`. None on `k_m` and `inertia`: C28 and C29 need them exact.

## Rejected approaches

- Reference test of the detent torque by `V(theta)`: tests of a part see only its pins. The current of a braked first
  step shows it instead.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test motor_stepper` | 14 passed; 0 failed |
| `lohuwika library-test library --part generic_motor_stepper` | 2 passed, 0 failed |
| `lohuwika-libcheck check --deny-warnings library/` | 55 files: 0 errors, 0 warnings |
| `--test library_parts --test loads --test motors --test docs_commands --test test_pairs` | 39, 22, 21, 7, 3 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` | 0 failed, 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |

Time, median of 3: `mot232_c03` 3.5 s (`speed_medium`), all others below 2 s.

## Test changes

None.

## Open problems

- An operating point with a load that nothing holds gives an angle without meaning, as in version 0.1.0.
