# 025 - Progress

Updated: 2026-12-26 08:10 UTC

## State

- Lock set (`20261226T072505Z-ce2cd14f`). Design done, implementation starts.

## Next step

- New module `crates/lohuwika-mcp/src/sim.rs`: runs registry, tools `sim_run`, `sim_status`,
  `sim_read_waveform`, `sim_stop`, `sim_run_tests`. Registered in `cli.rs` with one line.

## Decisions and assumptions

- 2026-12-26: open project from KiCad IPC `GetOpenDocuments` (code of LoHuWiKa#024, merged soon);
  no project: `no open document` (-32008 `no_document` of 024).
- 2026-12-26: netlist made by `lohuwika import kicad` into a private temporary folder, never into
  the project folder. `lohuwika run --progress=json -o <tmp>/result.csv`.
- 2026-12-26: R5: the tool waits until the run ends, at most 60 s; it answers `running` at once
  when the first estimate (`eta_s` of `--progress=json`) says the run takes longer than 60 s.
- 2026-12-26: `sim_run_tests` needs the fresh netlist and the expected value: `lohuwika test` gets
  `--netlist <file>` (replaces key `netlist`), `--filter <text>` (tests whose name contains it,
  none: `matched 0 tests`, exit 0) and `failure.limit` in test report 1.2.
- 2026-12-26: all `sim_*` tools need level `simulate`.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet.

## Open problems
