# 070 - Summary

- Result: `lohuwika run` reports every part above its rating. Limits `vmax`, `imax`, `pmax`,
  `pavg` on R, C, L, D, Q, M, V, I and in the table `[ratings]` of library parts (library
  format 0.2). `--ratings warn|strict|off`.
  Docs: [docs/api/ratings.md](../../../docs/api/ratings.md)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `b69b3fe`, `tickets/070-part-ratings-warnings/PROGRESS.md`

## Decisions

- 2026-12-22: the check reads the rows of the run; the solver does not know the limits. So the
  results stay the same bits, and every solver and `--record none` has the check.
- 2026-12-22: limits of a library part apply to the whole part: voltage between any two pins,
  current into any pin, power summed over the pins. 0 V meters at the pins, only with a limit
  that needs the current.
- 2026-12-22: `<n>` of E1090 is the number of table rows (exceeded limits), not of peaks: the
  table of R3 has no column for peaks.
- 2026-12-22: `at` is the first time above the limit (R2 "keep first time").
- 2026-12-22: a value above the limit by less than 1e-9 of it is no violation (rounding).
- 2026-12-22: messages show the element name in lower case (`r1`), as all netlist errors, with
  file and line in front.
- 2026-12-22: a part file with `format_version = "0.1"` and `[ratings]` is E0003: an old validator
  would refuse the unknown table.
- 2026-12-22: `.step`, `--mc`, `--wc` check every run. `.op` alone gives a notice.
- 2026-12-22: sources are V and I. E, G, B and S take no limits; their error is unchanged.

## Rejected

- Check inside the time loop: changes the hot path of two solvers for the same result.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test ratings` (C1 to C9, C11 to C13) | `17 passed; 0 failed` |
| `cargo test --release -p lohuwika-core --lib ratings` | `8 passed; 0 failed` |
| `lohuwika-libcheck`, 5 new fixtures (C7, C8) | all pass |
| golden results (C10) | unchanged, all pass |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2029 passed 0 failed 16 ignored |

The currents of diode, MOSFET and bipolar transistor are compared with the current of their
supply (Kirchhoff), forward, in breakdown and for both polarities.

## Test changes

- TC-070-1: expected library format `0.2` instead of `0.1`.
- TC-070-2: the fixture for an unsupported version uses `0.3`, because `0.2` is valid now.
- TC-070-3: new field in a struct literal, assertions unchanged.
- Reasons and evidence: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md)

## Open points

- ENG-15 keeps: limits between single pins (LIB-03), number of peaks with hysteresis, utilisation,
  source of a limit, findings in the JSON report.
- `lohuwika robust`, `test` and `report` do not check ratings.
- The current of D, Q and M has no share of the junction capacitances.
