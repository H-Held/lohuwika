# 187 - `run --reuse` of a file with `.tran` start: measurements differ without error

- Status: done
- Difficulty: medium (needs `lib.rs`, locked by 008 now)
- Task: none
- Requested by: cleanup 184 (review)
- Locked by: -
- Base: dev
- Branch: ticket/187-reuse-with-tran-start-wrong-measurements
- Merge into: dev
- Needs: none (008 done)
- Related: 166, 184
- Decision: none
- Version impact: Z

## Goal

`--reuse <file>` must give the same results as a new simulation, or refuse the file. With a
`.tran` start time it gives other `.meas` values and exit 0.

## Findings

- 2026-12-18, cleanup 184, reproduced on `3472733` (release build):
  netlist `V1 in 0 PULSE(0 1 1u 1n 1n 2u 100u)`, `R1 in out 1k`, `C1 out 0 1n`,
  `.tran 10n 40u 20u`, `.meas tran vmax max v(out)`.
  `run --format bin -o old.bin a.cir` and a new run: `vmax = 3.58512e-08`.
  `run --reuse old.bin a.cir`: `vmax = 3.5788e-08`, exit 0. The CSV is the same.
- Cause: the `-o` binary file drops the rows before the start (`table_file::write(..., start,
  ...)`) but keeps the full key; cache entries keep those rows because measurements use them
  (`cache.rs`, comment at `store`).

## Requirements

- R1: `--reuse` of a file written with a `.tran` start gives the same `.meas` values and
  output as a new run, or ends with E1461 (`result file has no circuit information`) or
  another documented error, exit 1. Decide which; document in `docs/api/cache.md`.
- R2: Files without a start time: `--reuse` unchanged.

## Edge cases and errors

- `.tran` start 0 and a start before the first sample: as R2.
- Cache entries (`--cache`): unchanged, they keep all rows.

## Affected areas

- `crates/lohuwika-cli/src/cache.rs` (`key_for_file`), `crates/lohuwika-cli/src/lib.rs` (`-o` with key), `docs/api/cache.md`.

## Out of scope

- Cache entry format; `.meas` evaluation.

## Decisions and assumptions

- 2026-12-21: R1 by E1461 (no key in such a file). See [SUMMARY](SUMMARY.md).
