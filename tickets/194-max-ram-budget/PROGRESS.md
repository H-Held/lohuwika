# 194 - Progress

Updated: 2026-12-21 14:30 UTC

## State

Code, tests, docs done. Measurements done (all pass, see below). Full test run running.

## Next step

Measurements: share sweep in 1 GiB cgroup (R3), RSS T vs 2T (R5), suite50 `same` (R4).
Then full test run, SUMMARY, merge.

## Decisions and assumptions

- 2026-12-21: limit in `Settings::max_ram` (`None`: auto), not a process-wide static. Usage
  counter of RAM blocks is process-wide (all tables): one budget per process (R6) when all
  runs get the same limit (CLI does that). Why: unit tests and in-process CLI calls run in
  parallel threads; a static limit would leak between them.
- 2026-12-21: auto budget = 60 % of (free room + results already in RAM). Free room = smallest
  of machine, cgroup v2, Windows job object. Results already in RAM are added back, else the
  budget would shrink while the results fill the RAM.

- 2026-12-21: size units binary (`M` = 1024^2), either case, decimal point allowed; `auto`
  only lower case (as `--threads auto`).
- 2026-12-21: invalid `max_ram` in the project file: exit 2 like `threads` (LoHuWiKa#008),
  text without code; `--max-ram` wins over the file, also `--max-ram auto`.
- 2026-12-21: `.step`/`--mc`/`--wc` take `max_ram` of the project file too (else ignored by
  steps); an unreadable project file is ignored there, as steps did before.
- 2026-12-21: `--timing` keys `ram_budget`, `ram_budget_bytes`, `ram_free_bytes`,
  `spilled_bytes` (C1 "temporary file seen", C3 "debug line").
- 2026-12-21: Windows job: process limit minus own commit (`PrivateUsage`), job limit minus
  job commit (`JobObjectMemoryUsageInformation`, else own commit). Innermost job only.
- 2026-12-21: packed blocks kept in RAM (temporary file full) do not count to the budget;
  they keep the 165 rule (free RAM minus 1 GiB above 64 MiB).
- 2026-12-21: results read back from the cache (`--cache`, `--reuse`) use `auto`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-core --lib -- sim::circuit` | 50 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --test max_ram` | 8 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --lib ram` | 2 passed |
| `cargo clippy -p lohuwika-core -p lohuwika-cli --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings` | pass (check only, not run) |

Measurements (details go to SUMMARY): share sweep in 1 GiB cgroup: 90 % peak 1002 MiB,
100 % killed, 60 % 697 MiB; C4 RSS(2T)/RSS(T) 1.003 CSV, 1.000 bin; C5 suite50 `same`
50 of 50 for default, `--max-ram 1G`, `--max-ram 64M`; C1 SHA-256 equal; speed geomean 1.00.

## Test changes

None.

## Open problems
