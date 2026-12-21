# 194 - Memory budget `--max-ram`

- Status: in-progress
- Difficulty: medium (option, Windows job limit, measurement)
- Task: none
- Requested by: Dennis (2026-12-18, performance order: resources, recording, parallel runs)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/194-max-ram-budget
- Merge into: dev
- Needs: none
- Related: 165, 166, 186, 199
- Decision: none
- Version impact: Y

## Goal

Since 165 the results go to a temporary file when free RAM runs low (`spill.rs`: Linux
`MemAvailable` and cgroup v2 `memory.max`, Windows `GlobalMemoryStatusEx`, reserve 1 GiB).
There is no way to set the budget by hand, the memory limit of a Windows job object is not
read, and the reserve is fixed. A run must be as stable on an 8 GB laptop as on a 128 GB
workstation, and a user must be able to force a limit (`--max-ram 8G`) to test this.

## Requirements

- R1: `lohuwika run --max-ram <size>` (`512M`, `8G`, bytes) sets the RAM budget of the results; `auto` (default) as today. Also `max_ram` in section `[simulation]` of the project file.
- R2: `auto` on Windows also reads the memory limit of the job object of the process (`JobObjectExtendedLimitInformation`); the smaller free room counts.
- R3: `auto` keeps at most 60 % of the free room for results (today: free minus 1 GiB); the share is a named constant with the measurement that chose it.
- R4: Results stay in RAM while they fit the budget; only then they go to the temporary file (as 165). Output byte-identical with and without `--max-ram`.
- R5: Peak RSS of a run with `--max-ram 1G` and twice the simulated time grows by at most 10 % (suite50 longest netlist, `--format bin` and CSV).
- R6: `--max-ram` also limits `--jobs` runs together (see 199): one budget per process, not per run.

## Edge cases and errors

- `--max-ram 0`, `-1`, `8X`: `error E1070: --max-ram needs a size like 512M or 8G, or auto`, exit 2.
- Budget smaller than one block of results: the run spills at once, no error.
- Temporary folder full: today's 165 error stays.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/spill.rs`, `table.rs`; `crates/lohuwika-cli/src/lib.rs` (option, project file); docs `docs/api/transient.md`.

## Out of scope

- GPU, other analyses than `run`.

## Decisions and assumptions

- 2026-12-18: 60 % of the free room from the performance order (Dennis); assumed, to be measured.
- 2026-12-18: error code E1070 (free range E1070 to E1079, assumed).
