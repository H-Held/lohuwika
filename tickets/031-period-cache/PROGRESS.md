# 031 - Progress

Updated: 2026-12-23 10:30 UTC

## State

Done. This branch, `ticket/031-period-cache--dev`, is the ticket on top of `dev` and of the branch
`ticket/299-shoot-first-row-source-current--dev`, without LoHuWiKa#200. `transition` uses the shooting code of `dev`,
which simulates one period after the other. Everything else is commit `89e916a1` of `ticket/031-period-cache`.

## Next step

Full local run and merge by the coordinator, after 299.

## Decisions and assumptions

- 2026-12-23: go. The study gives 99.99 % hits in the settled part for every q (limit of R1: 30 %).
- 2026-12-23: no table of end states. The compiled solver keeps its state and history, and its time moves on by whole
  periods. The simulated periods are one unbroken run, so no error adds up from jump to jump. Differs from the text
  of R2.
- 2026-12-23: no linear correction of the state. `Phi` decides instead how far the steady state is, and a drifting
  circuit is not replayed. Differs from the text of R2. Reason: `slow_rc.cir` in the study. A cache of
  quantised states would hit 50 % (q 3) or 81 % (q 10) of its periods and freeze the drift.
- 2026-12-23: q means q tenths of the tolerance of `--steady`, not q tolerances. With q tolerances q = 10 would
  break R6.
- 2026-12-23: circuits without a clock use the return to the edge (`Phi` without its part along the cycle). The plain
  `Phi^10` grows without limit from a small error in the eigenvalue 1.
- 2026-12-23: `skipped_periods` is written only with the option. The test of 019 fixes the other object.
- 2026-12-23: new warning W0372 with a reason when a settled circuit is not replayed. The ticket names no code for it.
- 2026-12-23: not with `--steady-stop`, `--shoot`, `--format bin` (no place for the comment) and `--fixed-step`.
- 2026-12-23: C14 compares both runs with a largest step of 1 us (`--max-step 1u`) and the unchanged limits. With the
  default step the full run misses the limits against its own next period, so it is no reference. The test checks this
  first.

## Ideas

- Fewer rows for circuits with ringing currents: a tolerance per column.
- The matrix could be skipped when all neighbouring changes are far below the tolerance.

## Rejected approaches

- States quantised without a look at the steady state: freezes a slow drift without a word.
- A replayed period taken without a look at rounding: two rows at one time, or a time that goes back, when the period
  fits the time steps. Found by the 30 s runs, `the_time_rises_from_row_to_row` watches it.
- `Phi` with a border for the phase: singular on the astable.
- Rows of a replayed period taken from edge to edge: the seam joins rows of two edges, edges moved by up to 20 ns.
- The cached run on the general solver: slower than the full run on the compiled one.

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

## Test changes

None.

## Open problems

- With the default step single values at an edge of the astable miss 1e-3 / 1e-6 in the full run and in the cached
  run (`docs/api/period-cache.md`). The solver decides this, not the cache.
- The estimated phase error is too small when the period locks to the time steps.
- An event inside of the circuit that no source and no state announces cannot be seen between two checks.
