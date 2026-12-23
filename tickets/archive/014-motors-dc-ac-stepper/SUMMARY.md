# 014 - Summary

- Result: `generic_motor_dc` 0.2.0: load torque and ambient temperature as drives, 14 signals with a closed
  power balance, features `brush_drop`, `coulomb_friction`, `thermal`. The rules for all motor parts are written
  down. Docs: [docs/api/library.md](../../../docs/api/library.md#motors).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/014-motors-dc-ac-stepper/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the part has format 0.2, `skip_list_is_valid` is not touched | drives need 0.2; the guard counts fixtures of `library/tests`, not parts |
| 2026-12-23 | `p_loss_extra` also holds `(k_e - k_t) * speed * i_arm` | else R5 is wrong for `k_e != k_t` |
| 2026-12-23 | Coulomb friction counts in `p_loss_fric` | R7 names `p_loss_extra` only for the brushes |
| 2026-12-23 | brushes: 1 MS above `v_brush`, 1 pS below | a smooth `tanh(i)` lets a current through, C10 allows none |
| 2026-12-23 | the angle is integrated at 1 V = 1e9 rad | its error never limits the time step |
| 2026-12-23 | `temp_winding` is the ambient without `thermal` | a signal cannot belong to a feature |
| 2026-12-23 | every parameter has a `max`, far above real motors | C3 and C4 need it; a value above it is E0202 now |
| 2026-12-23 | no tolerance for `k_e`, `k_t` | independent spreads would break the power balance |
| 2026-12-23 | C9 and C33 use the default motor | with the motor of C11, 5 % of the copper loss is 0.39 % of `p_el`: not detectable at 0.5 % |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test motors` (all checks, reverse rotation, transient against an own Runge-Kutta run) | 22 passed; 0 failed |
| `lohuwika library-test library --part generic_motor_dc` | 6 passed, 0 failed; the 2 old tests unchanged |
| `lohuwika-libcheck check --deny-warnings library/` | 44 files: 0 errors, 0 warnings |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2933 passed 0 failed 17 ignored (batch of 282 280 236 014 016) |

## Test changes

None.

## Not verified, open points

- **Default results bit for bit:** same text in circuits without diodes and switches (C15). Next to a diode or switch the
  solver takes other steps; speed and current differ by about 1e-7 relative (chopper, 5 ms). One unused drive in the
  old part already does this, so R3 and R4 cannot be met without it.
- C8: `.save` knows no column `s(...)`, so its error is the same for a signal that exists. `.meas` and
  `[[tests.expect]]` do not know them either.
- From an inertia of about 1000 kg*m^2 on the engine finds no operating point and warns; the old part too.
- `cargo deny` was not run; there is no new dependency. Windows: only by CI.
