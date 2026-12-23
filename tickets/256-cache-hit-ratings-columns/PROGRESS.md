# 256 - Progress

- Result: with ratings or `--report html` a stored result is read with all columns, like a fresh run.
- State: done, waits for the full run and the merge
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | all columns instead of an own list of needed ones | a fresh run does the same; ratings can need any column |

## Tests

- `stored_result_gives_the_same_ratings_and_curves` (cache and `--reuse`) fails without the fix: exit code 0 and "no violations" instead of 3 and E1090.

## Test changes

None, only new tests.

## Open points

- The error was in `dev` since ticket 226 (2026-12-22), in no release.
