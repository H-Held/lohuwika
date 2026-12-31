# 389 - Progress

- 2026-12-31: Base `e09931d5`. Cause found: the run went back to the small steps as soon as it had left them (8cd23ce4, ticket 160). Rule changed in both solvers.
- Next: suite50, full test run, CI.

## Test changes

None. New: `t389_the_run_leaves_the_small_steps_again`, `t389_small_steps_end_with_a_step_above_the_limit`.
