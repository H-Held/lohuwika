# 262 - Summary

- Result: the bounds of `.check` do not follow the sweep of a parameter; a source and a parameter with the same
  name can be swept together.
- Merged into: `dev`
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the parameter column is `param(<name>)` only when both names are equal | other CSV files keep their column names |

## Tests

- 2485 passed 0 failed 16 ignored (batch of 264 262 263 034 086)
- `a_check_uses_the_parameter_of_the_netlist` (fails without the fix), `a_source_and_a_parameter_with_the_same_name`,
  two parameters with the same name in `malformed_lines`.

## Test changes

None, only new tests and a new row in `malformed_lines`.

## Open points

None.
