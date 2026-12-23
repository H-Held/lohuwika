# 305 - Bug: peak memory with `--max-ram` varies by 20 MiB, CI fails now and then

- Status: in-progress
- Difficulty: hard
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/305-max-ram-peak-varies
- Merge into: dev
- Needs: none
- Related: 199, 082
- Decision: none
- Version impact: Z

## Goal

`c1_c5_the_budget_limits_the_runs_at_once` (`crates/lohuwika-cli/tests/many_runs.rs`) allows 64 MiB for `--jobs 8 --max-ram 40M`.
The same command needs between 42 MiB and 61 MiB on one machine (25 runs each on 8, 4 and 2 cores: median 50 MiB, largest 51,
57 and 61 MiB). The Linux CI failed twice at about this place of the test output (commits `4805b4e6`, `d052850a`; the log needs
a login, so the name of the test is derived from the line number, not read). The same code passed in a second run.

## Requirements

- R1: Find what holds the memory: results that wait for their turn, growing buffers, the allocator, or a run that starts too early.
- R2: The budget holds: the peak stays below the limit of the test with a clear distance, on any number of cores and with a slow disk. The limit of the test does not change.
- R3: Same output, no notice where none was before. No measurable loss of speed (median of 5).

## Edge cases and errors

- One core; 8 cores under load; output to a slow pipe.
- `--record none`, `--format bin`.

## Affected areas

- `crates/lohuwika-cli/src/` (`step_cmd.rs`, budget of 199), perhaps the storage of samples in core.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: two red Linux runs of batches, measured 2026-12-23.
