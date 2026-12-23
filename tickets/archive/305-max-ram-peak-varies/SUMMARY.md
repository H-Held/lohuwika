# 305 - Summary

- Result: the peak of the test command is at most 50.9 MiB (limit 64) on 1, 2, 4 and 8 cores, also with slow output.
  Before: up to 68.1 MiB. The memory of a written result goes back to the system at once (Linux, glibc).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/305-max-ram-peak-varies/PROGRESS.md` on the ticket branch, the commit before the
  archive commit

## Cause (R1)

The heap of glibc keeps blocks that are already free. Results do not wait too long and no run starts too early.

- A result has blocks of 1 MiB. At first glibc gives each its own pages. When the first one is freed, glibc
  raises its limit, and later blocks come from a heap per thread. Such a heap keeps freed blocks, and a run on
  another thread cannot use them.
- At the largest peak without the fix (malloc trace, 15 runs, 2, 4 and 8 cores): RSS 61.0 MiB, of it program file
  6.5, result blocks in use 30.0, CSV text 2.3, free but kept by the heaps 27.5
  (a part of these pages was never used, so the sum is larger).
- Blocks in use were never above 40.1 MiB in the 15 traces: the budget itself is right.
- CSV text waiting for the output: up to 5.8 MiB on 8 cores.
- Control: `GLIBC_TUNABLES=glibc.malloc.mmap_threshold=524288` alone lowers the largest peak on 2 cores from 60.6
  to 47.3 MiB, on 4 cores from 60.7 to 50.1 MiB.
- Slow output is worse: a pipe read at 40 MB/s on 4 cores gives up to 68.1 MiB without the fix, above the limit of 64 MiB.

## Decisions

- 2026-12-23: `mallopt(M_MMAP_THRESHOLD, 512 KiB)` in the new module `heap.rs`, one `unsafe` call, only Linux with
  glibc. It is the smallest change and needs no dependency.
- 2026-12-23: only with several jobs and from the first result above 1 MiB on. For every run, 1000 short `--mc` runs
  needed 6 % more CPU time (6.90 s, before 6.52 s).
- 2026-12-23: also without `--max-ram`. The `auto` budget has the same problem.
- 2026-12-23: the new tests are in `speed_medium`.

## Rejected

- Pool of blocks in `Table`: it needs a rule when the pool gives memory back, and more code in core.
- One heap for all threads (`M_ARENA_MAX`): all allocations of all threads wait for one lock.
- Shorter queue of CSV text: at most about 6 MiB, not needed.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli -- --skip speed_medium --skip speed_slow` | 1438 passed, 0 failed, 4 ignored |
| `cargo test --release -p lohuwika-cli --test many_runs speed_medium`, 3 times | `2 passed; 0 failed`, both together 11.9 s to 17.4 s on a loaded machine |
| the same without the call in `step_cmd.rs` | `written_results_leave_the_memory` fails: 55193600 bytes, limit 31.55 MiB |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| full local run after the merge of `dev` | 3368 passed 0 failed 17 ignored (batch of 300 303 305 306 307) |

C1, C2: peak of the command of the test in MiB, limit 64, machine under load (load average 12 to 25 on 8 cores).
"Slow": standard output to a pipe read at 40 MB/s.

| Cores | Before: median / largest | Now: median / largest | Slow, before | Slow, now | `--max-ram 400M`: smallest |
|---|---|---|---|---|---|
| 1 | 47.7 / 48.2 (15 runs) | 43.7 / 44.5 (100 runs) | not measured | 44.3 / 44.6 (15) | 72.1 (5, slow) |
| 2 | 54.3 / 60.6 (15) | 46.5 / 48.5 (100) | 56.0 / 61.1 (6) | 46.9 / 48.0 (15) | 73.9 (5) |
| 4 | 50.7 / 60.7 (15) | 48.5 / 50.1 (100) | 57.9 / **68.1** (6) | 49.6 / 50.2 (15) | 73.0 (5) |
| 8 | 49.6 / 50.7 (15) | 48.5 / 50.6 (100) | 51.8 / 54.2 (6) | 50.5 / 50.9 (15) | 75.9 (5) |

16 steps, `--max-ram 10.5M`, `--jobs 8`, before: up to 87.0 MiB. `--format bin`, 40M, now: at most 44.2 MiB (2, 4, 8 cores).

C3: CSV with `--jobs 1`, with `--jobs 8 --max-ram 40M` and of the old program: byte-identical.

R3, speed, `--jobs 8`, median of 15 runs in turns, wall time / CPU time in s. The machine was loaded, so the wall
time varies: the old program is there twice.

| Case | Before | Before, again | Now |
|---|---|---|---|
| 8 steps, `--max-ram 40M` | 2.16 / 2.90 | 2.12 / 2.90 | 2.24 / 2.90 |
| 8 steps, auto | 2.98 / 2.92 | 3.07 / 2.92 | 2.80 / 2.94 |
| 8 steps, `--max-ram 40M --format bin` | 1.61 / 2.40 | 1.71 / 2.42 | 1.74 / 2.43 |
| `--mc 1000`, small | 5.52 / 6.47 | 5.82 / 6.50 | 4.62 / 6.52 |

## Test changes

None. Two new tests.

## Not verified, open points

- `c1_c5_the_budget_limits_the_runs_at_once` leaves `one.csv` and `many.csv` (246 MB) in the temporary folder after
  every run: `Scratch` removes only files it wrote. A small or RAM based `/tmp` fills up, then the test fails.
  Not changed here, because it is an existing test. Fix: two `remove_file` calls after reading.
- The CI log was not read. That this test was the red one stays an assumption.
- Windows and macOS were not measured.
