# 390 - Progress

- 2026-12-31: Base `e09931d5`. The hang could not be shown on Linux: 200 runs of the whole program `cosim` on 3 cores beside 9 busy
  programs, 0 failed, 11 to 28 s each. No Windows machine here.
- By reading: each wait of the co-simulation for an endpoint has a limit (5 s in these tests, then E1022). Only writing to
  the connection has none. So a lost answer ends the run before the 20 s; a slow start of the process on Windows stays possible, not proven.
- A run that hangs now reports: time to start the process, size of the CSV, standard error; for tests with several parts also
  the connection of each part, the number of messages, the longest wait and the last messages.
- R1 stays open.

## Test changes

None in what is checked; the limit stays 20 s. New: `t390_a_run_that_hangs_tells_where_it_stood`.
