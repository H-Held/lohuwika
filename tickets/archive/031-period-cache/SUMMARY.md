# 031 - Summary

- Result: `lohuwika run --steady <probe> --period-cache [--cache-q 1|3|10] [--cache-guard <x>]` replays the
  cycles of a settled circuit and simulates a share of them as a check. Counters in `patterns.cache` of the progress
  JSON, comment line in the CSV, codes E0370 to E0372, W0370 to W0372. Library: module `period_cache`,
  `Settings::period_cache`, `SimResult::period_cache`, `Step::cache`.
  Docs: [period-cache.md](../../../docs/api/period-cache.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/031-period-cache/PROGRESS.md` on the ticket branch, the commit before the archive
  commit
- Basis: branch `ticket/031-period-cache--dev` on top of `ticket/299-shoot-first-row-source-current--dev`, without 200. 299
  must reach dev before or with this ticket.

## Study (R1): go

Share of the periods in the settled part that find an entry. PWM 1 s, astable 10 s (not 30 s, memory), `slow_rc.cir`
0.5 s as a warning.

| Circuit | q | Without correction | With linear correction |
|---|---|---|---|
| `pwm_rc.cir` | 1, 3, 10 | 99.99 % | 99.99 % |
| `astable.cir` | 1, 3, 10 | 99.99 % | 99.99 % |
| `slow_rc.cir` | 1 | 0.00 % | 99.52 % |
| `slow_rc.cir` | 3 | 49.76 % | 99.52 % |
| `slow_rc.cir` | 10 | 80.68 % | 99.52 % |

`Phi` for the correction: exp(-T / RC) for the low-passes, 0 for the astable from edge to edge.
A cache that compares states only would replay the slow circuit while it still drifts. So the code does not do this.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | differs from R2: the solver keeps its state and moves on in time, no table of end states | the simulated periods are one unbroken run, errors do not add up |
| 2026-12-23 | differs from R2: no linear correction of a state. `Phi` tells how far the steady state is; a circuit that still drifts is not replayed | no wrong result without a word |
| 2026-12-23 | differs from R1: q means q tenths of the tolerance of `--steady` | with q tolerances q = 10 breaks R6 |
| 2026-12-23 | new warning W0372 `period cache: <reason>, running without cache` | the ticket has no code for a settled circuit that must not be replayed |
| 2026-12-23 | not with `--steady-stop`, `--shoot`, `--format bin`, `--fixed-step` | no meaning together, or no place for the comment |
| 2026-12-23 | the comment line also tells how many periods in the range were simulated | the checks lie in between |
| 2026-12-23 | `skipped_periods` only with the option | the test of 019 fixes the object without it |
| 2026-12-23 | C14 compares both runs with a largest step of 1 us, limits unchanged | with the default step the full run misses the limits against its own next period: no valid reference |

No replay, each with a test: no pattern, chaos, a slow sine or another source that does not repeat, a source that is a
formula of the time, a drift, no single steady state, general solver, too few periods left. A step of a source in
the run is simulated.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core` (lib, golden, golden_crosscheck, invariants, sim, stepwise, shooting, step_limit, compiled_fallback, compiled_parts, compiled_threads, pin_drive, probe_columns) | 309 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-cli --test period_cache` (C1 to C16) | 25 passed; 0 failed; 3 ignored |
| the 3 ignored ones (astable 30 s with a step of 1 us and with the default, study of the whole runs) | 3 passed; 0 failed |
| `cargo test --release -p lohuwika-cli` (lib, cache, differential, docs_commands, measure, progress, ratings, shooting, shooting_auto, steady, step, test_pairs) | 294 passed; 0 failed; 3 ignored |
| old branch with LoHuWiKa#200 against this branch: output, messages, exit code of 36 runs without `--period-cache` and 64 with it | 0 differ |
| `--steady` with and without the cache, old branch against this one, 3 circuits, medians of 5 | equal within 6 ms |
| clippy, whole workspace; fmt | clean |
| full local run | 3526 passed 0 failed 20 ignored (batch of 322 299 031 316) |

## Checks of eval.md

- All passed, C1 to C16. C13: solving 10.6 times faster (0.183 s, not 1.936 s), with a CSV 5.3 times. Medians of 5 runs
  on a loaded machine.
- C14, `--max-step 1u` for both runs, limits 1e-3 / 1e-6, no allowance, three circuits (as it is, another start, other
  values), 3 s and 30 s. The test first checks the full run against its own next period.

| Run | Full run against its next period: above the limits, largest share | Cached run against the full run | Phase error |
|---|---|---|---|
| 3 s, step 1 us, three circuits | 0 of 600 each, below 1e-5 | 0 of 600 each, 0.079, 0.079, 0.088 | at most 0.11 ns |
| 30 s, step 1 us, three circuits | 0 of 600 each, below 1e-5 | 0 of 600 each, 0.079, 0.079, 0.088 | at most 8.8 ns |
| 3 s, default step, as it is | 3 of 600, 2.90 | 4 of 600, 1.85 | 42 ns |
| 30 s, default step, as it is | 1 of 600, 1.09 | 1 of 600, 1.37 | 51 ns |
| 30 s, default step, another start | 2 of 600, 1.55 | 1 of 600, 2.02 | 84 ns |
| 30 s, default step, other values | 0 of 600, below 1e-5 | 0 of 600, 0.086 | 2.7 ns |
- The 30 s runs found a bug of the cache: rows at the same time, or a time that goes back by rounding, when the period
  fits the time steps. Fixed; `the_time_rises_from_row_to_row` and C13 fail with the old code.
- W0370 cannot be forced from the command line. The drop is tested through the library, the text in a unit test.

## Test changes

None.

## Not verified, open points

- Windows was not run here.
- The estimated phase error is too small when the period locks to the time steps (0.4 ns told, 8.8 ns measured).
- An event inside of the circuit that no source and no state announces cannot be seen between two checks.
- The CSV of the astable is hardly smaller (1.14 GB, not 1.20 GB): its currents ring, so nearly all rows stay.
