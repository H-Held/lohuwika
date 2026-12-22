# 251 - Summary

- Result: messages on the page of `run --report html` show no folder of the netlist, only the last
  part of a `--library` folder and `~` for the home folder. Standard error and JSON are unchanged.
  Docs: [report.md](../../../docs/api/report.md#html-page).
- Merged into: dev
- Version impact: Z
- Last complete progress: commit `bd578e7`, `tickets/251-html-report-folder/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | own function in `html_report.rs`, not `Redactor` of `lohuwika-trace` | that one knows only the home folder and removes texts that look like secrets |
| 2026-12-22 | other absolute paths stay on the page | not part of the ticket, the docs say so |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-cli --test html_report`, before the fix | 13 passed; 1 failed |
| same, after the fix (C1 to C5 in `messages_show_no_local_folder`) | 14 passed; 0 failed |
| clippy, whole workspace | clean |
| CI on Windows, commits `bd578e7` and `5e80466` | test step failed. The log needs a login; cause found by reading: in `messages_show_no_local_folder` the new test expected `\` in messages about libraries, they always have `/`. Test corrected before the merge, program unchanged |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2124 passed 0 failed 16 ignored |

## Test changes

None.

## Not verified, open points

- The JUnit report was not compared; its code is unchanged.
