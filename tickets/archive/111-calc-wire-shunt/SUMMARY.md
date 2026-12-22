# 111 - Summary

- Result: `lohuwika calc wire`, `awg`, `shunt`, `ripple`, `decap`, each with `--json`.
  Docs: [docs/api/calc.md](../../../docs/api/calc.md)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `bd7f350`, `tickets/111-calc-wire-shunt/PROGRESS.md`

## Decisions

- 2026-12-22: `calc wire` prints `checked  voltage drop only, not heating`. A short wire can keep
  the drop and still get too hot. An ampacity table is not in the ticket.
- 2026-12-22: without `--max-drop` the limit is 3 % of `--voltage` (common for installations,
  assumed). Without both: usage error.
- 2026-12-22: `calc shunt` takes the series value below the exact one, so the voltage stays inside
  the range of the converter. The power rating belongs to the exact value.
- 2026-12-22: IEC 60228 starts at 0.5 mm²; 0.14, 0.25 and 0.34 mm² are the usual thin sizes.
- 2026-12-22: `awg` is text in JSON, because `4/0` is no number. `none`: 4/0 is too thin.
- 2026-12-22: `--temp` from -50 to 200 °C: the linear law of the resistance holds there (assumed).
- 2026-12-22: E1390 has exit 1 and no hint on the usage: the input is valid.
- 2026-12-22: status was `blocked` by 069, which was done already. Set to `ready`, then locked.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test calc_sizing` (C1 to C13) | `12 passed; 0 failed` |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 1981 passed 0 failed 16 ignored |

## Test changes

- TC-111-1: expected list of tools gets the five new names. Reason and evidence:
  [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md)

## Open points

- No ampacity (heating) of cables. Useful as a next calculator.
