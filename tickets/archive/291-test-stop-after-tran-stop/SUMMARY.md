# 291 - Summary

- Result: `run.stop` of a `lohuwika test` replaces the stop time where `.tran` is read, before anything uses it. A test
  gives the same table as `lohuwika run` with that stop time in `.tran`. Docs: [test.md](../../../docs/api/test.md).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/291-test-stop-after-tran-stop/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `ImportOptions::stop` is applied in `Importer::transient`, not in each source | new sources cannot have the bug again |
| 2026-12-23 | the default of the largest step follows from `run.stop` too | R1 asks for the result of `run` |
| 2026-12-23 | a `.tran` tstart or a `.meas` or `.fft` window that does not fit `run.stop` is an error, before the test ran | C3 asks for the message of `run` |
| 2026-12-23 | no key `run.step` | R2 names it, but it does not exist (E1440). Tests use other steps in `.tran` |

Checked, no change needed: `--max-step`, `--fast`, `--cosim`, `--power`, `--shoot`, `.step` over a parameter in `.tran`,
`--live`, `library-test`. Reasons: `PROGRESS.md`. `--shoot` and `.step` were tried with runs, the others only read.

## Tests

| Command | Result (summary line) |
|---|---|
| `stop_of_the_test_equals_the_stop_of_tran` (C1, C2) before the fix | failed: `V1 a 0 sin(0 1), .tran 10u 1m, stop 4 ms: not the table of .tran 10u 4m` and 7 more lines |
| `stop_of_the_test_gives_the_errors_of_that_tran` (C3) before the fix | failed: `PASS s`, exit code 0 instead of 1 |
| `cargo test --release -p lohuwika-cli --test test_cmd` | 29 passed; 0 failed |
| `lohuwika-cli` and `lohuwika-spice` without medium and slow tests | 1582 passed; 0 failed; 4 ignored |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 3189 passed 0 failed 17 ignored (batch of 296 291 292 231 232) |

## Test changes

None.

## Not verified, open points

- Existing projects: a test whose `run.stop` is below the `.tran` tstart or cuts a `.meas` window now fails with an
  error. The changelog says so.
- Medium and slow tests were not run here.
