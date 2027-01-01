# 390 - Test `t157_c2_c3_input_at_the_stop_time` hung once for 20 s

- Status: paused
- Difficulty: medium (rare: the reason is not known)
- Task: none
- Requested by: Henry
- Locked by: none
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
- 2026-12-31: R2 is done: 200 of 200 runs of the whole program `cosim` passed on Linux, on 3 cores beside 9 busy programs (11 to 28 s each).
  The hang did not show. R1 is open, no run shows the reason; not tried on Windows, where it happened.
- 2026-12-31: by reading: each wait for an endpoint ends after 5 s with E1022, only writing to the connection has no limit. So a lost answer
  does not explain 20 s; a slow start of the process on Windows is possible, not proven.
- 2026-12-31: merged with 389: a run that hangs reports the time to start the process, size of the CSV and standard error; tests with several
  parts also the connection of each part, number of messages, longest wait and last messages. Limit still 20 s.
- 2026-12-31: paused. Next step when it fails again: `no connection` for all parts: the process did not start in time. Many messages and a
  long wait: read the message after it. All messages up to `bye`: the end of the process.
- 2026-12-31: `t390_a_run_that_hangs_tells_where_it_stood` failed once on Windows beside other builds with `no connection`: the process had not
  connected within the 1 s of the test. Alone it passed 12 of 12 times. This supports the slow start of the process as the reason (R1, not proven),
  and 1 s is too short for this test on a busy machine.
- 2027-01-01: the same test failed in two full runs on Windows (debug and release build, 392), again with `no connection`. Right after them
  it passed 5 of 5 times alone and in 4 of 4 runs of the whole program. The 1 s of this test includes the start of the process.
