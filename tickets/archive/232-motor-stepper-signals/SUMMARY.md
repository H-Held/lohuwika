# 232 - Summary

- Result: `generic_motor_stepper` 0.2.0: load torque as a drive, 14 signals from `angle` and `steps` to `p_loss_fric`,
  feature `detent`. Lost steps under overload show in `steps`. Docs:
  [docs/api/library.md](../../../docs/api/library.md#motors).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/232-motor-stepper-signals/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | tests in `motor_stepper.rs`, references in `data/motor_stepper/` | 231 runs at the same time; no merge conflicts |
| 2026-12-23 | C28 runs with `friction=2e-3` | ideal currents do not damp; with the default 1e-4 the rotor resonates and loses steps, in an own Runge-Kutta run too |
| 2026-12-23 | C30: default and `-detent` are equal in every digit; version 0.1.0 is compared within 1e-8 | every signal is one more unknown of the solver and changes the rounding (up to 1.3e-9) |
| 2026-12-23 | `torque_el` without the detent torque, own signal `torque_detent` | R15 names the static torque of the current only |
| 2026-12-23 | also `p_loss_fric` and `rpm`; no `p_loss_extra` | R5 needs the friction; there is no other loss |
| 2026-12-23 | `t_load` within +-100 N*m, as the drive | with 1e4 N*m a run of 1 ms takes 50 s |
| 2026-12-23 | `angle_deg` has the unit `1` | the part format has no degree |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test motor_stepper` (C1, C3, C7, C28 to C32, C36, power balance, transient against an own Runge-Kutta run) | 14 passed; 0 failed |
| `lohuwika library-test library --part generic_motor_stepper` | 2 passed, 0 failed; the old test unchanged |
| `lohuwika-libcheck check --deny-warnings library/` | 55 files: 0 errors, 0 warnings |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 3189 passed 0 failed 17 ignored (batch of 296 291 292 231 232) |

## Test changes

None.

## Not verified, open points

- **C30 to 1e-12 against version 0.1.0 is not reached:** 1.3e-9, see the decision. The CSV has 10 digits.
- Near a resonance the result depends on the smallest error, so single lost steps are not reproducible to the step there.
- The power balance with `+detent` and with full steps holds only for the mean over whole steps.
- An operating point with a load that nothing holds gives an angle without meaning, as before. Start with `uic`.
- `cargo deny` was not run; there is no new dependency. Windows: only by CI.
