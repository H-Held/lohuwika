# 299 - Progress

Updated: 2026-12-23 13:00 UTC

## State

Done. This branch, `ticket/299-shoot-first-row-source-current--dev`, is the fix on top of `dev` without LoHuWiKa#200, which
waits for a decision. LoHuWiKa#173 is in `dev`. The fix is that of the branch
`ticket/299-shoot-first-row-source-current`, commit `c4cc4279`.

## Next step

Full test run, merge into `dev`. The old branch is no longer needed for `dev`.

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
| `cargo test --release -p lohuwika-core --lib --test shooting --test stepwise` | 232 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test shooting --test shooting_auto --test steady --test ratings --test test_pairs --test docs_commands` | 99 passed; 0 failed |
| the new tests with the unfixed code (on the old branch) | `shoot299_c01_...` and `shoot299_checks_...` fail with 1.8555e-4 A, 0.012651 V, E1001 and E1090; `shoot299_c02_...` checks the checker and passes |
| 55 runs with `--shoot`, two other builds of `dev` without the fix against this branch | 0 differ after the first row; the first row differs in 51 |
| 66 runs (55 with `--shoot`), old branch with LoHuWiKa#200 against this branch | 19 differ, all with `--shoot`; see the open problems |
| clippy, whole workspace; `cargo fmt --all --check` | clean |

## Test changes

None in this ticket.

## Open problems

- LoHuWiKa#200 changes the output of `--shoot` also with one thread: it takes the size of the change of a state from
  the period with free time steps. This rule alone, put into this branch for a trial, gives the bytes of the old branch
  in all 66 runs. The solution in the comment line stays, but in 5 circuits of 28 the time steps of the run differ so
  much that the number of rows changes. This is for 200, nothing of it is in this branch.
