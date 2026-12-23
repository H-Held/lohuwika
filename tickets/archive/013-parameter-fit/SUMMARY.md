# 013 - Summary

- Result: `lohuwika fit <netlist>` finds parameters of library parts with which the simulation matches a measurement
  file. Report with standard errors and the quality of every target; values that the data do not give are named with
  the reason. Docs: [fit-parameters.md](../../../docs/api/fit-parameters.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/013-parameter-fit/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `fit rational` stays; `--library`, `--measurement`, `--param`, `--target` or a file as first argument mean the new fit | `fit` and `fit poly` keep their messages |
| 2026-12-23 | condition number after the columns of `J` have size 1; no influence is a check of its own | else it depends on the units |
| 2026-12-23 | W0290 also when two parameters differ by less than the error of the finite differences, or the standard error is above a factor of e | else such a value would look good; goes beyond R5 |
| 2026-12-23 | `std_err` is `null` where the data do not give the value | a number would mislead |
| 2026-12-23 | new E0300 (measurement outside of the simulated time), E0301 (unit), W0291 (`step_too_small`) | the ticket names no text; nothing is dropped silently |
| 2026-12-23 | `error[E0297]: ...` with a colon, `warning: W0290 ...` and a `notice:` line with the reason | as all other codes; C20 has no colon |
| 2026-12-23 | bounds wider than the part allows are cut, with a notice | the part refuses such values |
| 2026-12-23 | explain texts are in the docs, not in `lohuwika-libcheck explain` | as 012, a guard fixes that list |
| 2026-12-23 | own parallel loop, not the runs of `.step` | those are tied to CSV and progress lines |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test fit` (C1 to C22, closed solution of the motor, standard error, weights, 16 old tests) | 45 passed; 0 failed |
| `cargo test --release -p lohuwika-math -p lohuwika-spice` without speed tests | 360 passed; 0 failed |
| `cargo test --release -p lohuwika-cli` with `--lib --bins` and `test_pairs`, `cli`, `cli_binary`, `usage_errors`, `docs_commands`, `library_parts`, `stimulus`, `motors`, `version`, `measure`, `step` | 279 passed; 0 failed |
| C19: 3 parameters, 2 targets, 200 points, release build, machine under load | 0.57 s, median of 5 runs (limit 60 s) |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 3264 passed 0 failed 17 ignored (batch of 281 298 013 173 304) |

The reference of `fit013_measurement_from_the_closed_solution`, C11, C22 and the standard error is a formula in the test, not the engine.

## Test changes

None.

## Not verified, open points

- Checked only with synthetic data; no real measurement was there.
- One start: a bad start can end in a wrong minimum. The docs say so.
- `lohuwika run` does not read the file of `--write-params` yet.
- `fit` does not show W0260 (drive outside of its limits); `run` does.
- `cargo deny` was not run; there is no new dependency. Windows: only by CI.
