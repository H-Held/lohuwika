# 195 - Recording only the signals of the checks, and a time window

- Status: in-progress
- Difficulty: medium (column choice exists in 165, window new)
- Task: none
- Requested by: Dennis (2026-12-18, performance order: resources, recording, parallel runs)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/195-record-checks-window
- Merge into: dev
- Needs: none
- Related: 165, 054, 196, 197
- Decision: none
- Version impact: Y

## Goal

Default stays the full recording (fair comparison with the baseline and LTspice). For test
runs, regressions and long sweeps a user wants less RAM and I/O: only the signals the
`.meas`/`.check` lines need, or only a time window.

## Requirements

- R1: `lohuwika run --record checks` writes only `time` and the signals the `.meas` lines read; default `--record all` unchanged byte for byte.
- R2: `--window <t1>,<t2>` writes only rows with t1 <= time <= t2 (the measurements still see the whole run).
- R3: RAM of the results and size of the output fall measurably (`suite50` longest netlist: bytes written and peak RSS in SUMMARY).
- R4: Works with `.step`, `--mc`, `--wc` (062, 063) and `--format bin`.

## Edge cases and errors

- `--record checks` without `.meas`: `error E1071: --record checks needs a .meas`, exit 2.
- `--window 2m,1m` or a window outside `.tran`: `error E1072: --window needs t1 < t2 inside the .tran time`, exit 2.
- `--record checks` with `--save`: usage error `--save cannot be used with --record checks`, exit 2.

## Affected areas

- `crates/lohuwika-cli/src/lib.rs` (`save_columns`; today the full table is kept
  as soon as `.meas` exists), `record_cmd.rs`, `step_cmd.rs`, `table_file.rs`; `crates/lohuwika-core/src/sim/circuit/table.rs`; docs.

## Out of scope

- Ring buffer and failed runs only (197), metrics only (196).

## Decisions and assumptions

- 2026-12-18: option names `--record` and `--window` instead of one `--output-mode` (each answers one question; assumed).
- 2026-12-21: R3 needs streaming like 196 when `.meas` is present; half of the table size as limit (assumed).
