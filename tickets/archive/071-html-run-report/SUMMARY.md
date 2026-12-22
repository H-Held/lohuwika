# 071 - Summary

- Result: `lohuwika run --report html <file>` writes one offline page with result, settings, checks,
  ratings, warnings, curves and netlist; `--report-signals` chooses the curves.
  Docs: [docs/api/report.md](../../../docs/api/report.md#html-page)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `9e77945`, `tickets/071-html-run-report/PROGRESS.md`

## Decisions

- 2026-12-22: one group per unit, at most 5 signals per plot. 20 curves in one plot are not readable.
- 2026-12-22: the legend is HTML text below the picture, so long names wrap.
- 2026-12-22: the page shows the file name of the netlist without its folder, also in errors and
  warnings, as the trace pages of 075 do: it is made to be shared.
- 2026-12-22: the note about more than 20 signals is also a notice on standard error.
- 2026-12-22: an HTML report keeps every signal in memory, also with `--save` and `--record checks`,
  so that it can show signals that are not in the CSV.
- 2026-12-22: no JavaScript at all; a Content-Security-Policy in the page forbids it.
- 2026-12-22: columns `s(<instance>.<signal>)` of library parts have no unit and cannot be chosen.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test html_report` (C1 to C5, C7 to C11) | `13 passed; 0 failed` |
| C6: screenshot with Firefox (headless) of a page with 3 voltages and 2 currents | axes, units, grid and legend visible |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2083 passed 0 failed 16 ignored |

## Test changes

None. New tests only.
