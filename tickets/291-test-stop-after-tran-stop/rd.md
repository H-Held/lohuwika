# 291 - Bug: `lohuwika test` with a longer `run.stop` keeps the `.tran` stop for some sources

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/291-test-stop-after-tran-stop
- Merge into: dev
- Needs: none
- Related: 012, 289
- Decision: none
- Version impact: Z

## Goal

`run.stop` of a test replaces the stop time of `.tran`. Some sources are built before that with the old stop time. No message,
wrong result. With `V1 a 0 telegraph(seed=3 ton=0.2m toff=0.2m low=0 high=5)`, `.tran 10u 1m` and
`run = { analysis = "tran", stop = "10 ms" }`, v(a) stays at 5 V from 1.2 ms on. `pulse(0 5 0 1n 1n)` with stop 3 ms falls
to 0 V at 1 ms. `sin(0 1)` with stop 4 ms has 4 periods instead of 1.

## Requirements

- R1: A test with `run.stop` gives the same result as `run` with that stop time in `.tran`, for every source whose values depend on the stop or the step.
- R2: The same for `run.step` and for a stop below the one of `.tran`.

## Edge cases and errors

- Every other place that reads the stop time during the import is checked too: noise sources, `.meas` windows, `.stim`.

## Affected areas

- `crates/lohuwika-spice/src/import/interference.rs` `telegraph`, `import/sources.rs` `pulse`, `sine`, the `test` command.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by cleanup 289, shown by a run.
