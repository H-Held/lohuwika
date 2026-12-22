# 195 - Summary

- Result: `run --record checks` writes only time and the signals of the `.meas` lines, `--window
  <t1>,<t2>` only a time window. Rows go to the measurements one by one, only the chosen part is
  kept. `--format bin` works with `.step`, `--mc`, `--wc`.
  Docs: [docs/api/table-file.md](../../../docs/api/table-file.md)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `b273d6f`, `tickets/195-record-checks-window/PROGRESS.md`

R3, C5: `filt_l2_resonator_chain60.cir` (largest result of suite50, 183 columns) with one `.meas`:

| Option | CSV, bytes | Peak RSS, bytes |
|---|---|---|
| `--record all` | 304 982 390 | 350 842 880 |
| `--record checks` | 3 567 848 | 10 334 208 |
| `--window 100u,110u` (of 220 µs) | 13 662 183 | 19 042 304 |

## Decisions

- 2026-12-22: the current of a resistor has no column of its own. `--record checks` writes its two
  node voltages, from which the measurement computes it.
- 2026-12-22: `duty`, spectrum figures and `.fft` need the whole run: notice, all signals stay in
  memory, the file is as small. No error: the result is right.
- 2026-12-22: a window over the whole `.tran` time counts as no window, so a binary file keeps its
  key for `--reuse`.
- 2026-12-22: every bad `--window` text is E1072, also `a,b` or a single value.
- 2026-12-22: `--format bin` with many runs (R4, C8) was refused before. The file has the columns of
  the CSV. A failed run has no rows there. `--digits` stays refused: only the first column keeps all
  bits, and that is the run number, not the time.
- 2026-12-22: `--record checks` wins over `.save` of the netlist.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test record_checks` (C1 to C4, C6 to C9) | `12 passed; 0 failed` |
| suite50 `same`, base `ticket/070-part-ratings` | `same: 50 of 50 equal` |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2042 passed 0 failed 16 ignored |

C7 measures the peak memory of two processes: 120 columns, more than 30 MB of table.

## Test changes

- TC-195-1: `checks` is a valid value of `--record`.
- TC-195-2: `--format bin` with `.step` is no longer refused, `--digits` is.
- Reasons and evidence: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md)
