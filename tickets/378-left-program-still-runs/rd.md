# 378 - A program left behind by `kicad-cli` still ran once

- Status: paused
- Difficulty: medium (rare: the reason is not known)
- Task: INT-10
- Requested by: dennisclaude1
- Locked by: none
- Base: dev
- Branch: ticket/378-left-program-still-runs
- Merge into: dev
- Needs: none
- Related: 356, 375, 376
- Decision: none
- Version impact: Z

## Goal

`kicad_cli::tests::a_finished_run_leaves_no_program_behind` (`crates/lohuwika-mcp/src/kicad_cli.rs`) passes in every run. On 2026-12-31 it
failed in 1 of 100 runs of all unit tests of `lohuwika-mcp` (4 runs at a time, Linux, 4 cores) with `sleep <pid> still runs`: the program
that the script left behind ran for 5 s more. The other 99 runs passed.

The reason is not known. It can be the test or `Program::finish` (`crates/lohuwika-mcp/src/leftovers.rs`), which kills the process group.

## Requirements

- R1: The reason is found and written down, with a run that shows it.
- R2: The test passes in 200 runs of all unit tests, 4 at a time.
- R3: If the program is wrong: fix it, with a test that fails before. If the test is wrong: `Test-Change` record.
- R4: `import` in `sim.rs` kills its program also after an error of `waitid`, as `kicad_cli.rs` does (found by cleanup LoHuWiKa#379).

## Edge cases and errors

- The answer of `killpg` is not looked at today. An error there would be a hint.

## Affected areas

- `crates/lohuwika-mcp/src/leftovers.rs`, `kicad_cli.rs`.

## Out of scope

- Windows: only the process itself is killed there.

## Decisions and assumptions

- 2026-12-31: found while testing LoHuWiKa#376.
- 2026-12-31: 264 more runs of the tests of `kicad_cli` and `leftovers`, 8 at a time, on a free machine: all passed. The other tests or a busy
  disk seem to matter.
- 2026-12-31: R2 (200 of 200 runs), R4 and C3 are done and merged (batch of 328). The test prints `stat`, `status` and `wchan` of a program that still
  runs. R1 is open: no run shows the reason. R4 has no test: an error of `waitid` cannot be provoked from outside.
- 2026-12-31: one unit test of `lohuwika-mcp` failed once more, right after a new build. Its name was not kept, so it may be another test. 13 more
  runs of that kind passed.
- 2026-12-31: paused. Next step when it fails again: read the printed state. `D`: a busy disk. `S` with another group (5th value of `stat`): the
  program was not in the group. `S` with the right group: the signal was not sent.
