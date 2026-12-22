# 197 - Keep only failed runs, ring buffer around the failure

- Status: in-progress
- Difficulty: hard (ring buffer, rerun)
- Task: none
- Requested by: Dennis (2026-12-18, performance order: resources, recording, parallel runs)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/197-record-on-fail-ring
- Merge into: dev
- Needs: none (196 done)
- Related: 062, 063, 195, 112
- Decision: none
- Version impact: Y

## Goal

Sweeps, Monte Carlo and test runs produce mostly passing runs. Their waveforms are not
needed; a failed run should keep its full waveform, or at least the points around the
failure.

## Requirements

- R1: `--record on-fail` with `.step`, `--mc`, `--wc`: CSV rows only of runs where a check failed (columns as 062/063); passing runs only in the statistics.
- R2: `--record pre-post=<x>,<y>`: of a failed run only the last x points before and the next y points after the time the check failed (first failing check).
- R3: A failure found only at the end (for example `avg` over the run): the run is repeated with full recording (same values, same bits); the repeat is named on stderr.
- R4: RAM and output of a sweep where 1 of 100 runs fails: at most 1/50 of `--record all` (measured, SUMMARY).

## Edge cases and errors

- `--record on-fail` without `.check`: `error E1075: --record on-fail needs a .check`, exit 2.
- `pre-post=0,0`: `error E1076: pre-post needs x + y > 0`, exit 2.

## Affected areas

- `crates/lohuwika-cli/src/step_cmd.rs`, `table_file.rs`, `measure_cmd.rs`.

## Out of scope

- Single runs without `.step`/`--mc`/`--wc`: `on-fail` keeps the whole run (no saving).

## Decisions and assumptions

- 2026-12-18: repeat instead of a ring buffer of the whole run when the failure is known only at the end (performance order allows both; repeat needs no RAM).
- 2026-12-21: R4 measured with `--jobs 1` and at least 2 GB full output (20 MB per run), so the process base load does not decide (assumed).
