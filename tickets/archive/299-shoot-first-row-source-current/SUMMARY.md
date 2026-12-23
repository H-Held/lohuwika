# 299 - Summary

- Result: with `lohuwika run --shoot`, every column of the first row belongs to the steady state. Before, source currents,
  nodes without a capacitance, part signals and pin currents were those of an earlier Newton iteration; `.check` and
  `--ratings strict` could fail because of it. Docs: [shooting.md](../../../docs/api/shooting.md#output).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/299-shoot-first-row-source-current/PROGRESS.md` on the ticket branch, the commit
  before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the first row takes all unknowns that are no states from the end of the converged period | same point of the cycle, already solved |
| 2026-12-23 | the run itself still starts from the old vector | it is only a first guess; all later rows keep their bits (R2) |
| 2026-12-23 | branch `ticket/299-shoot-first-row-source-current--dev`, from `dev`, without 200 | 200 waits for a decision, the fix does not need it |

## Rejected approaches

- Start the run from the corrected vector: changes the last digits of later rows.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core --lib --test shooting --test stepwise` | 232 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test shooting --test shooting_auto --test steady --test ratings --test test_pairs --test docs_commands` | 99 passed; 0 failed |
| the new tests with the unfixed code (on the old branch) | `shoot299_c01_...` and `shoot299_checks_...` fail with 1.8555e-4 A, 0.012651 V, E1001 and E1090; `shoot299_c02_...` checks the checker and passes |
| 55 runs with `--shoot`, two other builds of `dev` without the fix against this branch | 0 differ after the first row; the first row differs in 51 |
| 66 runs (55 with `--shoot`), old branch with LoHuWiKa#200 against this branch | 19 differ, all with `--shoot`; see the open problems |
| clippy, whole workspace; `cargo fmt --all --check` | clean |
| full local run after the merge of `dev` | 3526 passed 0 failed 20 ignored (batch of 322 299 031 316) |

## Test changes

None.

## Not verified, open points

- Windows was not tried; CI runs there.
- 200 changes the time steps of `--shoot` runs also with one thread (size of the change of a state). Its text says "the last
  printed digit". In 5 circuits of 28 the number of rows changes too. To be settled in 200.
