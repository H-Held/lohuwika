# 199 - `--jobs` limited by the RAM budget, files and timing per run

- Status: in-progress
- Difficulty: medium (scheduler, file names)
- Task: none
- Requested by: Dennis (2026-12-18, performance order: resources, recording, parallel runs)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/199-jobs-ram-and-per-run-files
- Merge into: dev
- Needs: none (194 done)
- Related: 062, 063, 194
- Decision: none
- Version impact: Y

## Goal

`--jobs` starts as many runs as cores. Large runs at once can run out of RAM. Before a
run starts, the scheduler must check the budget of 194. Users also want one output file
and one `--timing` record per run.

## Requirements

- R1: Before a run starts, the free part of the budget of 194 must hold the expected size of its results (first run measured, then estimated); else the run waits. Output unchanged.
- R2: `-o <dir>/` with `.step`/`--mc`/`--wc`: one file per run `<dir>/<run>.csv`, header as a single run plus no step column.
- R3: `--timing` with several runs: one record per run plus the sum (today refused).
- R4: `--max-ram 1G --jobs 12` on a run that needs 400 MB each: at most 2 at once, no out-of-memory.

Cause today: each run ends in `t.into_samples()` (`step_cmd.rs`), so all results
sit in RAM despite the budget of 194. C1 must fail on the base.

## Edge cases and errors

- Expected size of one run larger than the budget: one run at a time, notice `notice: --jobs 1 because of --max-ram`.

## Affected areas

- `crates/lohuwika-cli/src/step_cmd.rs`, `timing.rs`.

## Out of scope

- GPU.

## Decisions and assumptions

- 2026-12-18: estimate from the first finished run (assumed).
