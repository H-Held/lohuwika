# 260 - Summary

- Result: no false violation at a limit of 0 or for a curve in a branch that is not used; `.dc` reports a curve
  used outside of its data.
- Merged into: `dev`
- Version impact: Z

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | tolerance at a limit of 0: 1 uV, other units 1e-9 | the solver connects every node to ground with 1 TOhm; at 1 MOhm that is about 1 uV per volt nearby; limits other than 0 keep 1e-9 of their value |
| 2026-12-23 | conditions are collected along the tree and become the `when` of the limit | the check already knows conditions; several uses of one curve with the same argument are joined with "or" |
| 2026-12-23 | in a sweep only the ranges of curves are checked, not `[[limits]]` | the documentation of 064 says so; a curve outside of its data gives wrong points |

## Tests

- 2442 passed 0 failed 16 ignored (batch of 254 258 259 260 261)
- `a_limit_of_zero_has_a_tolerance`, `strict_curve_counts_only_in_the_used_branch`, `dc_sweep_beyond_the_data_of_a_strict_curve`,
  `dc_sweep_beyond_the_data_with_warn_and_off`. The wrong results before are in the report of
  [cleanup 254](../../../docs/reviews/2026-12-23-254-cleanup.md).

## Test changes

None, only new tests.

## Open points

- `c && curve(x)` and `limit()` read the curve always.
- The JSON report of a sweep has the violation under `errors`, not under `limits` (there is no time).
