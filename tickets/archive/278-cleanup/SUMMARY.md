# 278 - Summary

- Result: review of the 19 tickets 262 to 277, 034, 086, 099, 019, 229. 10 bugs found (tickets 279, 280, 283, 284, 285), 8
  findings in code and docs fixed, 9 kept or skipped. Report:
  [docs/reviews](../../../docs/reviews/2026-12-23-278-cleanup.md)
- Merged into: dev
- Version impact: none

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | Two reviews by agents that did not write the code, split by crates | 5 of the 10 bugs give a wrong result or lose a file without a message |
| 2026-12-23 | Small changes in files next to locked tickets (252, 012) | all these locks belong to the same session, the lines do not overlap; nothing in the files these tickets change |

## Tests

- core, spice, libformat, libcheck 1086 passed; cosim, math and 12 CLI test files 288 passed; CLI 1102 passed; layout, route,
  trace 328 passed (the 4 browser tests need Chromium, CI runs them)
- Old and new program: 16 runs and imports and 216 `layout` calls give the same output
- Full local run: 2750 passed 0 failed 17 ignored (batch of 252 012 278)

## Test changes

None. No test changed, merged or removed.

## Open points

- Skipped files for the next cleanup: see the report.
