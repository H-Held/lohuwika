# 070 - Progress

- State: implemented, tests of core, spice, libformat, libcheck and `--test ratings` pass.
- Next: rows in `docs/TEST_PAIRS.md`, merge `dev`, full run, merge.

## Decisions (2026-12-22)

- The check reads the rows of the run, the solver is unchanged: results stay bit-identical.
- Limits of a library part apply to the whole part; 0 V meters at its pins, only with a limit
  that needs the current.
- `<n>` of E1090 = rows of the table (exceeded limits), so both numbers agree.
- A value within 1e-9 above the limit is no violation (rounding of the solver).
- Average power has no time columns.
- Table for `.step`, `--mc`, `--wc` per run. `robust`, `test`, `report` do not check.

## Test changes

- TC-070-1, TC-070-2, TC-070-3: see `docs/TEST_CHANGES.md`.
