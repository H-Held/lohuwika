# 261 - Summary

- Result: nested `round`, `asin`, `acos` and `atan2` in part files take a time that grows with the length of the
  expression.
- Merged into: `dev`
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `fold` and the comparison of trees remember nodes with several parents only | trees of netlists have none, so they cost nothing more |
| 2026-12-23 | registers of the tape are used again, but only after all 64 were used | up to 64 repeated subtrees the tape stays exactly as it was |
| 2026-12-23 | at most 1 048 576 instructions per expression, else `expression nested too deeply (more than 1048576 steps)` | an expression that needs more than 64 values at once could still grow without limit |

## Measured

One run each, `lohuwika run` with one part, `.op`:

| Expression | Before | After |
|---|---|---|
| `round` nested 16 times | 0.77 s | 0.007 s |
| `round` nested 100 times | does not end (20 times: 18 s) | 0.010 s |

## Tests

- 2442 passed 0 failed 16 ignored (batch of 254 258 259 260 261)
- `deep_nesting_is_fast` (does not end without the fix), `more_shared_values_than_registers`.

## Test changes

None, only new tests.

## Open points

None.
