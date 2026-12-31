# 390 - Test `t157_c2_c3_input_at_the_stop_time` hung once for 20 s

- Status: in-progress
- Difficulty: medium (rare: the reason is not known)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/390-cosim-test-hang
- Merge into: dev
- Needs: none
- Related: 157, 384
- Decision: none
- Version impact: none

## Goal

`t157_c2_c3_input_at_the_stop_time` (`crates/lohuwika-cli/tests/cosim.rs`) failed in one quick run on Windows with `no end within 20 s`. After that it passed 236 times, 100 of them with the code before the change. Two of the runs took 4 s and 6 s longer than normal. The reason is not known: test, program or a busy machine.

## Requirements

- R1: The reason is found and written down, with a run that shows it.
- R2: The test passes in 200 runs of the whole test program `cosim` under load.
- R3: If the program is wrong: fix it, with a test that fails before. If the test is wrong: `Test-Change` record.

## Edge cases and errors

- Raising the 20 s is not a solution.

## Affected areas

- `crates/lohuwika-cosim/`, `crates/lohuwika-cli/tests/cosim.rs`.

## Out of scope

- Speed of the program start.

## Decisions and assumptions

- 2026-12-31: found by the test rebuild LoHuWiKa#384. Not fixed there, because a fix changes behaviour.
