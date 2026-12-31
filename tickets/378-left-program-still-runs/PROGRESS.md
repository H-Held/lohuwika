# 378 - Progress

Updated: 2026-12-31 04:13 UTC

## State

- R4 done: `import` in `sim.rs` kills its program also after an error of `waitid`. No test: that error cannot be provoked from outside.
- R2 done: 200 of 200 runs passed.
- R3, C3: seen. Without `killpg` in `finish` the test fails.
- R1 open: the reason is not shown. The test now prints `stat`, `status` and `wchan` of the program that still runs.

## Next step

- When the test fails again (CI or local): read the printed state. `D` with a place in `wchan`: a busy disk. `S` with another group in
  `stat` (5th value): not in the group. `S` with the right group: the signal was not sent.

## Decisions and assumptions

- 2026-12-31: the ticket stays open without the reason (C1). R4 and the output of the state are merged alone.

## Rejected approaches

- More time than 5 s in the test: hides the reason.

## Tests

| Command | Result |
|---|---|
| all unit tests of `lohuwika-mcp`, 200 runs, 4 at a time (debug) | 200 passed, 0 failed |
| `cargo test -p lohuwika-mcp --lib` right after a new build, 13 runs with the whole output kept | 122 passed each time |
| the same once before | 121 passed, 1 failed in 10.04 s; the output was cut, so the name of the test is not known |
| `a_finished_run_leaves_no_program_behind` without `killpg` | fails after 27 s, state `S`, `hrtimer_nanosleep` |

## Test changes

None. Only the text of the assertion got longer.

## Open problems

- One unit test of `lohuwika-mcp` failed once more (row 3). It may be this one or another one.
