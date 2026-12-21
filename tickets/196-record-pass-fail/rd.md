# 196 - Pass/fail mode: measurements while running, no waveform

- Status: in-progress
- Difficulty: hard (measurements on the stream)
- Task: none
- Requested by: Dennis (2026-12-18, performance order: resources, recording, parallel runs)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/196-record-pass-fail
- Merge into: dev
- Needs: none
- Related: 054, 195, 197, 112
- Decision: none
- Version impact: Y

## Goal

When a test only checks pass/fail or key values (max, min, overshoot, rise time,
frequency), the raw waveform is not needed. Evaluated while the run goes, each block can be
dropped once it is used: RAM no longer grows with the simulated time.

## Requirements

- R1: `lohuwika run --record none` writes no CSV, only the measurement table and the exit code; values equal to the full run (same bits).
- R2: Peak RSS with `--record none` does not grow with the simulated time (T and 4T: at most +10 %).
- R3: Measurements that need the whole run (`find ... at=` after the end of a window, `trig/targ` over long spans) work; those that cannot run on the stream are named in the docs and refused: `error E1073: .meas <name>: needs the whole run, not with --record none`.
- R4: With `.step`/`--mc`: only the measurement tables and statistics.

## Edge cases and errors

- `--record none` with `-o`: `error E1074: --record none writes no file`, exit 2.

## Affected areas

- `crates/lohuwika-spice/src/measure.rs` (evaluation per block), `crates/lohuwika-core` (block callback), `crates/lohuwika-cli`.

## Out of scope

- FFT on the stream.

## Decisions and assumptions

- 2026-12-18: name `--record none` (assumed, see 195).
