# 014 - Progress

Updated: 2026-12-23 07:00 UTC

## State

Done: `generic_motor_dc` 0.2.0 with drives, signals, features; tests, docs. Not committed.

## Next step

Review, full test run, merge.

## Decisions and assumptions

- 2026-12-23: part format 0.2 for the part (drives need it). `skip_list_is_valid` is not touched: it counts the fixtures in
  `library/tests`, not the parts, and the case `library .` was left out before.
- 2026-12-23: `p_loss_extra` also holds `(k_e - k_t) * speed * i_arm`. Without it R5 is wrong for `k_e != k_t`.
- 2026-12-23: Coulomb friction counts in `p_loss_fric`. R7 names `p_loss_extra` only for the brushes.
- 2026-12-23: brushes are a current source `1e6 S * (|v| - v_brush)` with 1 pS below `v_brush`, not `v_brush * tanh(i)`.
  A smooth sign would let a current of its own scale through, C10 allows none.
- 2026-12-23: the angle is integrated at 1 V = 1e9 rad. Its error then never limits the time step of the motor.
- 2026-12-23: `temp_winding` is the ambient temperature without `thermal`: a signal cannot belong to a feature.
- 2026-12-23: every parameter has a `max` (C3, C4 ask for it), far above real motors. A netlist with a value above it
  now gets E0202.
- 2026-12-23: no tolerance for `k_e` and `k_t`: two independent spreads would break the power balance.
- 2026-12-23: C9 and C33 use the default motor. With the motor of C11 5 % of the copper loss is 0.39 % of `p_el`, and the
  check could not find it.
- 2026-12-23: plain Python instead of numpy for `reference.py`; own Runge-Kutta run for the transient.

## Rejected approaches

- `tau` signal for the angle: it needs limits that depend on the time and loses angle with `tau`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test motors` | 22 passed; 0 failed |
| `cargo test --release -p lohuwika-cli` with `library_parts`, `loads`, `stimulus`, `test_pairs`, `docs_commands`, `site`, `part_limits` | 143 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` | 0 failed |
| `lohuwika library-test library --part generic_motor_dc` | 6 passed, 0 failed |
| `lohuwika-libcheck check --deny-warnings library/` | 44 files: 0 errors, 0 warnings |
| clippy, whole workspace; fmt | clean |

`speed_medium`: C3, 38 runs, 3 s (three runs, busy machine).

## Test changes

None.

## Open problems

- Bit for bit: in circuits of sources, R, L and C the old columns are the same text (C15). With a diode or switch next to
  the motor the solver takes other steps. One unused drive in the old part has this effect already, so R3 and R4 cannot be met
  without it. Chopper with diode, 5 ms: 17930 and 17811 rows, speed and current differ by up to 1e-7 relative.
- `.save`, `.meas` and `[[tests.expect]]` know no column `s(...)`. C8 therefore gives the general `.save` error, also for a
  signal that exists.
- From an inertia of about 1000 kg*m^2 on the engine finds no operating point; the old part has this too.
