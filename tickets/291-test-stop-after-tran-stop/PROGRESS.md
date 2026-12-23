# 291 - Progress

Updated: 2026-12-23 07:42 UTC

## State

Done, not merged. `ImportOptions::stop` replaces the stop time where `.tran` is read (`Importer::transient`), before
sources, parts, `.meas` and `.fft` read it. `lohuwika test` no longer changes the settings after the import.

## Next step

Review, full test run, merge.

## Decisions and assumptions

- 2026-12-23: the netlist is built as if `.tran` had the stop of the test. So the default of the largest step
  (`min(tstep, (tstop - tstart) / 50)`) also follows from `run.stop`. R1 asks for the result of `run`.
- 2026-12-23: a `.tran` tstart at or above `run.stop`, and a `.meas` or `.fft` window outside of it, is now an error of
  the test. Before, such a test ran. C3 asks for the message of `run`.
- 2026-12-23: R2 names `run.step`. This key does not exist: `run` has only `analysis` and `stop`, others are E1440. No
  key was added. The tests use other steps in `.tran` instead.
- 2026-12-23: a `.tran` line with a stop time that is not positive stays an error, also with `run.stop`.

## Other places that change the stop or the step after the import

| Place | Finding |
|---|---|
| `lohuwika test` | the only place that set `settings.stop` after the import. Fixed |
| `--max-step`, `--fast`, `.options fast` | given to the import, applied there. The step of `.tran` for `pulse` edges stays the print step, as documented |
| `--cosim`, `--power` with fast mode | go back to the normal largest step after the import. No source depends on the largest step |
| `--shoot` | own copy of the settings for the periods, `.tran` stop and sources stay. `sin(0 1)` and `pulse` tried with a run |
| `.step` over a parameter in `.tran` | directives differ, so a new import (`changed_values`). Run with `T` = 1m and 4m: same rows as two single runs |
| `lohuwika run --live` | writes the rows of `.step` or tolerance runs, changes no time |
| `lohuwika library-test` | own settings, sources get the stop of the test |

## Rejected approaches

- Repair in `telegraph`, `pulse`, `sine`: every new source could have the bug again.

## Tests

| Command | Result (summary line) |
|---|---|
| both new tests before the fix | failed, message below |
| `cargo test --release -p lohuwika-cli --test test_cmd` | 29 passed; 0 failed |
| `cargo test --release -p lohuwika-cli -p lohuwika-spice` without medium and slow | 1582 passed; 0 failed; 4 ignored |
| clippy, whole workspace | clean |

Before the fix, `stop_of_the_test_equals_the_stop_of_tran`:

```text
V1 a 0 telegraph(seed=3 ton=0.2m toff=0.2m low=0 high=5), .tran 10u 1m, stop 10 ms: not the table of .tran 10u 10m
V1 a 0 pulse(0 5 0 1n 1n), .tran 10u 1m, stop 3 ms: not the table of .tran 10u 3m
V1 a 0 sin(0 1), .tran 10u 1m, stop 4 ms: not the table of .tran 10u 4m
```

and 5 more lines. `stop_of_the_test_gives_the_errors_of_that_tran`: `PASS s`, exit code 0 instead of 1.

## Test changes

None.

## Open problems

None.
