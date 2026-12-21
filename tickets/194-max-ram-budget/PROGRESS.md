# 194 - Progress

Updated: 2026-12-21 13:50 UTC

## State

Started. Design done, code next.

## Next step

Budget in `lohuwika-core` (`spill.rs`, `table.rs`), option `--max-ram` and project key
`max_ram` in `lohuwika-cli`, `--timing` fields, docs, tests, measurements.

## Decisions and assumptions

- 2026-12-21: limit in `Settings::max_ram` (`None`: auto), not a process-wide static. Usage
  counter of RAM blocks is process-wide (all tables): one budget per process (R6) when all
  runs get the same limit (CLI does that). Why: unit tests and in-process CLI calls run in
  parallel threads; a static limit would leak between them.
- 2026-12-21: auto budget = 60 % of (free room + results already in RAM). Free room = smallest
  of machine, cgroup v2, Windows job object. Results already in RAM are added back, else the
  budget would shrink while the results fill the RAM.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
