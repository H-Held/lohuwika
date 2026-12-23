# 294 - Summary

- Result: `nan`, `inf` and numbers that are too large, also only after the prefix (`"1e308 kV"`), are errors with file and line in
  every kind of value of a part file, in expressions, curve files and measurement files. Docs:
  [SPEC.md](../../../library/SPEC.md#52-quantity-strings).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/294-library-values-nan-inf/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | no new code: E0033 in a field, E0080 in an expression, E0091 and E0263 in data files | E0033 already stood for infinite inductor values |
| 2026-12-23 | infinity is allowed nowhere (R2 has no case) | the specification gives it no meaning; a limit that does not exist is left out |
| 2026-12-23 | numbers in expressions count too | the engine refused them already, only the check did not |
| 2026-12-23 | `[inductor]` pairs and `coupling` keep their messages | they refused these values before |

## Tests

| Command | Result (summary line) |
|---|---|
| `lohuwika-libcheck`, `lohuwika-libformat`, `lohuwika-spice`, 5 test files of `lohuwika-cli`, without slow classes | 725 passed; 0 failed; 2 ignored |
| 5 new tests with the old source | all fail |
| every number of the valid fixtures and of `library/parts` replaced, one at a time (script, not committed) | all refused, only node names accepted |
| clippy, whole workspace | clean |
| full local run | 3143 passed 0 failed 17 ignored (batch of 238 293 294 295 297) |

## Test changes

None.

## Not verified, open points

- A library with `max = inf` or `max = nan` as "no limit" no longer loads. The message says to leave the value out only in
  `explain E0033`.
- A unit conversion of a measurement column can still overflow above about 1e306 (rad/s to rpm).
