# 412 - Summary

- Result: in `lohuwika live` the 300 ms of a changed board count from the end of the look that found the change and end at the start of a look. A slow
  look no longer makes them shorter.
- Merged into: dev. Version impact: Z.
- Last complete progress: commit `da820ed2`, `tickets/412-live-debounce-short/PROGRESS.md`

## Reason

The program took the time before it read the file. The unit test with a look of 50 ms settled at 1300 ms, the save can be as new as 1050 ms. This is the
likely reason of 0.2887 s in the CI run 53081904839, not a proven one: its log does not show how long the looks took.

## Rejected approaches

- The time after the look for both ends: a slow look could then settle content that it found before the 300 ms were over
  (`t412_a_slow_look_does_not_settle_early`).

## Tests

New: `t412_the_300_ms_count_from_the_end_of_a_slow_look` (fails without the fix), `t412_a_slow_look_does_not_settle_early`.

| Command | Result |
|---|---|
| CI 53178876818 at `da820ed2` | Linux, Windows, cargo deny: success |
| all tests at `da820ed2` (Windows, local, release build, two parts side by side) | 5407 passed, 1 failed, 25 ignored |
| `cargo test -p lohuwika-cli --release --locked --test cosim` after that, 3 times | 69 passed, 1 ignored, each time |

The one failure is `t390_a_run_that_hangs_tells_where_it_stood` with `no connection`, known from LoHuWiKa#390 and not touched here.

## Test changes

None. The limits of `c1_the_lines_come_within_1_s` are as before.
