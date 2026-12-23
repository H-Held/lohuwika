# 231 - Progress

Updated: 2026-12-23 08:00 UTC

## State

Done in the worktree: both parts, tests, reference script, docs. Not committed; the coordinator reviews, commits and pushes.

## Next step

Full test run after the merge of `dev`.

## Decisions and assumptions

- 2026-12-23: tests in `tests/motor_induction.rs`, references in `tests/data/motor_induction/`, docs in
  `docs/parts/induction-motors.md`. Reason: 232 runs at the same time; fewer merge conflicts.
- 2026-12-23: new parameter `f_line` (50 Hz), only for the signal `slip`. A part does not know the supply frequency, and R9
  names no parameter for it.
- 2026-12-23: the drive `load_torque` of the 3-phase part goes to +-1000 N*m, not +-100 as in R3 of 014. C19 needs 105 N*m.
- 2026-12-23: states are stator currents and rotor flux linkages. Then every winding is a resistor, its transient inductance
  and one voltage source; no loop or cut of inductors only. The reference script uses stator and rotor flux linkages.
- 2026-12-23: the flux signals have no `unit`: the part format does not know Wb. A new unit is a change of the format.
- 2026-12-23: C35 locks the rotor with 1e6 kg*m^2. With 1e3 the starting torque alone gives 1.1e-5 after 20 ms, more than
  the limit of 1e-6. The limit is unchanged. The first row of a `uic` run has 0 in every signal; it is left out.
- 2026-12-23: C22 starts at 150 rad/s: a motor on two phases has no starting torque, so its mean would be 0.
- 2026-12-23: `l_aux` is the leakage inductance of the auxiliary winding with its real turns, as `r_aux`.
- 2026-12-23: additional signals `i_sa`, `i_sb`, `i_ra`, `i_rb`.
- 2026-12-23: tolerance on the resistances only.

## Rejected approaches

- `slip` from the turning speed of the stator flux: without meaning at the start and for one phase.
- Reference tests of the parts with a load: the operating point before the run is a motor that the load turns backwards.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test motor_induction` (C1, C3, C7, C18 to C27, C32, C35, reverse rotation, two transients against an own Runge-Kutta run) | 18 passed; 0 failed |
| `lohuwika library-test library` | 116 passed, 0 failed; 5 of them new |
| `lohuwika-libcheck check --deny-warnings library/` | 57 files: 0 errors, 0 warnings |
| `--test library_parts --test motors --test docs_commands --test test_pairs` | 39, 22, 7, 3 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` | 0 failed, 2 ignored |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |

Time, median of 3: `mot231_c03` 11.1 s and `mot231_c19` 2.3 s (`speed_medium`), all others below 2 s.

## Test changes

None.

## Open problems

- An operating point is a motor at direct voltage. Runs need `uic`; documented.
