# 271 - Progress

Updated: 2026-12-23 03:45 UTC

## State

Done. New module `crates/lohuwika-cli/src/outputs.rs`; every command with an output file asks it before it writes.
Not committed.

## Next step

Full test run and merge by the coordinator.

## Output options

| Command | Outputs | Inputs they are compared with |
|---|---|---|
| `run` | `-o`, `-o <dir>/` (file of a run), `--live file:`, `--op-out`, `--fft-out` and its further files, `--events`, `--report` | netlist, included files, project file, `--reuse`, `--cosim`, `--power`, library files |
| `convert` | `-o` | table file (old text) |
| `import asc` | `-o` | schematic, files the netlist includes |
| `test` | `-o` | project file, netlist, included files, library files |
| `report` | `--pdf` | project file, netlist, included files, sources |
| `robust` | `--json` | netlist, included files, project file |
| `emi` | `--json`, `--png` | result file, limit file |
| `trace` | `--html` | trace files |
| `layout` | `--loss-out`, `--png`, `--view` | board, config, `--sim` |
| `mech` | `--json` | board, config |
| `route` | `--out`, `--json` | board (`--out`: E1363 as before), config |

Not checked: folders (`--trace <dir>`, `--png-dir`), the cache, `layout --save-config` and `--save-baseline` (own
names, wanted).

## Decisions and assumptions

- 2026-12-23: plain usage error, no new code: like the old check of `convert`.
- 2026-12-23: same file is device and inode on Linux and macOS, `canonicalize` on Windows. A file that is not there
  yet: canonical folder and name; links that lead nowhere are followed.
- 2026-12-23: devices, pipes, folders, `/dev/stdout` and its like, and `/proc` are not compared; files in `/dev/shm` are.
- 2026-12-23: included files and libraries are looked for only when an output replaces an existing file, and the
  netlist is read twice only when it contains `.inc` or `.lib`.
- 2026-12-23: `--reuse a.bin -o a.bin` is refused too. It worked before and replaced the stored result.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test outputs` (C1 to C3) | 9 passed; 0 failed |
| the same without the check (`clash` gives nothing) | 6 tests fail, 2 passed; 6 failed (before the test for `/dev/shm`) |
| all test files of `lohuwika-cli` one after the other, fast tests | 937 passed; 0 failed; 3 ignored; `--lib`: 88 passed |
| clippy, whole workspace | clean |

## Test changes

None.

## Open problems

- Windows not run here: hard links and two new names that differ only in case are not found there.
- The time of the check was not measured.
