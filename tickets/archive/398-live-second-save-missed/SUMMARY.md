# 398 - Summary

- Result: the program misses no save. Two saves 500 ms apart count as one change when the program gets no time between them (busy computer); change 1 is
  then the last state. The old test waited for a change 2 that never comes. The test now waits for the checks of the first save.
- Merged into: dev. Version impact: none.
- Last complete progress: commit `bb2ee1be`.

## Reason

`t398_a_program_without_time_sees_one_change` stops the program (`SIGSTOP`) for both saves: one change with the content of the second save, no line
after it. This fits the CI run 52990849416: all 3000 runs of change 1, then nothing. The log of that run does not show which content change 1
had, so it is the likely reason there, not a proven one. No way was found by which the program itself can miss a content: every look compares time,
length and creation time, and reads the content for 2.5 s after a new stamp.

## Tests

New: `t398_the_last_of_two_saves_is_analysed` (0, 10, 100 and 500 ms apart, same size), `t398_a_program_without_time_sees_one_change` (Linux).
With a planted fault (only the length of the file counts) the first one fails.

| Command | Result |
|---|---|
| `c6_a_second_move_cancels_the_first_analysis`, 200 runs, 3 at once beside a build with all cores (Linux) | 200 of 200 ok, load average up to 18 |
| all tests of `live_board` and the CI at the ticket commit `7025d13d` (run 53053497464) | ok on Linux and Windows |
| all tests of the workspace at `bb2ee1be` (Linux, local, release build; one batch with 361 and 334) | 4738 passed, 35 ignored; 4 browser tests of `field` fail, no browser here |
| CI 53057032941 at `bb2ee1be` | Linux, Windows, cargo deny: success |

Not checked: 200 runs on Windows (R3, C4); no Windows machine here. The Windows CI ran the test once.

## Test changes

TC-398-1.
