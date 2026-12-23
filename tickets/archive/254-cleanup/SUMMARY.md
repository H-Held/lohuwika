# 254 - Summary

- Result: review of 251, 177, 226, 227, 253, 085, 219, 064, 150, 011. 6 findings in the code fixed, 1 missing
  test added, 8 bug tickets (255 to 262) and 1 for speed (263), 1 finding kept. Report:
  [docs/reviews](../../../docs/reviews/2026-12-23-254-cleanup.md)
- Merged into: dev
- Version impact: none

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | Two reviews by agents that did not write the code | earlier cleanups had only the author; this one found 8 bugs |
| 2026-12-23 | 255, 256, 257 done and merged before this cleanup | wrong results, loss of files, red test runs |
| 2026-12-23 | Based on the batch branches that were not on `dev` yet | same code, no waiting |
| 2026-12-23 | Speed of pin currents is an own ticket (263), not part of this one | inner loop of the solver |

## Tests

- 2442 passed 0 failed 16 ignored (batch of 254 258 259 260 261)
- Outputs before and after: 212 calls of `run` and `library-test` identical, 39 binary files with the same rows.

## Test changes

None changed or removed. New: `sweep_without_or_with_too_many_points`.

## Open points

- `cargo clippy` with one build folder for several worktrees used an old build of another worktree and reported
  wrong errors. Use one folder per worktree.
- Skipped files: none.
