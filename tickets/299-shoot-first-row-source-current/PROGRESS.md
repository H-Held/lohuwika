# 299 - Progress

Updated: 2026-12-23 08:55 UTC

## State

Done, not committed. The branch contains `ticket/200-shooting-parallel-periods` and
`ticket/173-shooting-auto-period` as merges, because both change the same file.

## Next step

Review, full test run, merge. 200 and 173 must reach `dev` first or together with this ticket.

## Decisions and assumptions

- 2026-12-23: cause: the start of the run is the end of the Newton iteration before, with the new states put in.
  Unknowns that are no states (source currents, nodes without a capacitance, part signals, pin currents) stayed
  those of the older iteration.
- 2026-12-23: the first row takes these from the end of the converged period, which is the same point of the cycle.
  The states stay the ones found.
- 2026-12-23: the run still starts from the old vector. It is only the first guess of the first step, and with it all
  later rows keep their bits (R2).
- 2026-12-23: the cleanup 298 found wrong net voltages, a failed `.check` and a false E1090 from the same cause. The
  title of the ticket names currents only, R1 names all columns; both are tested.

## Rejected approaches

- Start the run from the corrected vector: another first guess changes the last digits of later rows (against R2).
- Solve the equations again at t = 0: more code, and the solution is known already.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core --lib --test shooting --test stepwise` with a filter on names | 108, 3 and 18 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test shooting --test shooting_auto --test shooting_jobs --test test_pairs --test docs_commands --test steady --test ratings` | 106 passed; 0 failed; 1 ignored (benchmark of 200) |
| the new tests with the unfixed code | `shoot299_c01_...` and `shoot299_checks_...` fail with 1.8555e-4 A, 0.012651 V, E1001 and E1090; `shoot299_c02_...` checks the checker and passes |
| 8 runs with `--shoot`, old program against new one | only the first row differs, there only source currents and `v(m)` |
| 3 runs without `--shoot` | CSV and messages equal |
| clippy, whole workspace; `cargo fmt --all --check` | clean |

## Test changes

None in this ticket. TC-173-1 comes with the merge of 173.

## Open problems

None.
