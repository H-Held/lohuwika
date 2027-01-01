# 412 - Progress

Updated: 2027-01-01 18:14 UTC

## State

Fix and tests done. `t412_the_300_ms_count_from_the_end_of_a_slow_look` fails without the fix (settled at 1300 instead of 1350 ms).

## Next step

All tests, CI, merge.

## Decisions and assumptions

- 2027-01-01: the 300 ms start at the end of a look and end at the start of a look, so a slow look never makes them shorter.

## Rejected approaches

- The time after the look for both ends: a slow look could then settle content that it found before the 300 ms were over.

## Test changes

None.
