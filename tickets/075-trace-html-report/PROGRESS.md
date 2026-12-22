# 075 - Progress

- State: done on the branch. Next: CI green, then merge.
- How: `lohuwika_trace::html` builds both pages from `Stats` and `ToolChange`.

## Decisions and assumptions

- 2026-12-22: `--html` writes in addition. Standard output stays the same with and without `--json`.
- 2026-12-22: the bar of the time shows the median per call. The JSON answer has no other time.
- 2026-12-22: the page names trace files without their folder. Reason: the page is made to be shared.
- 2026-12-22: a page that cannot be written gives exit 1 and no report on standard output.

## Tests

- `cargo test -p lohuwika-trace`: all passed (37).
- `cargo test -p lohuwika-cli --test trace_cli`: 18 passed; 0 failed.

## Open problems

None.
