# 011 - Progress

Updated: 2026-12-22 19:50 UTC

## State

All requirements done. Waits for the merge queue (after LoHuWiKa#150, whose branch is merged here).

## Next step

Merge `dev`, full run, `SUMMARY.md`, merge. Then 229 and 230 can start.

## Decisions and assumptions

- 2026-12-22: the fan has a state machine (its speed pulses), so it stays on the `SKIP` list until 229.
  C13 and C19 use a copy of the shipped fan without this state machine; three of its four reference
  tests pass there.
- 2026-12-22: curves and branches are nodes of the expression language of `lohuwika-spice`, not modules
  of `lohuwika-core`. The core gets a normal behavioural source with exact slopes.
- 2026-12-22: `s(<instance>.<branch>)` is the current in A for every quantity (C24). A signal with the
  same name is E0209.
- 2026-12-22: `extrapolation = "error"`: the solver may pass outside while it iterates, so the check
  looks at the results, as a limit of the part: E1470, exit code 3; E0206 in `library-test`.
- 2026-12-22: C25 uses `.probe`: `.meas` and `.probe` know only `v()` and `i()`.
- 2026-12-22: `SKIP` lines and E0208 name what is missing and its ticket (229 or 230).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test loads` | `15 passed; 0 failed` |
| `lohuwika library-test library` | `48 passed, 0 failed, 6 parts skipped, 0 parts without test` |
| fast tests of libformat, libcheck, spice, cli | passed |

## Test changes

- TC-011-1: three tests of `library_parts.rs`: loads without a state machine are simulated now.

## Open problems

- `.meas` and `.probe` cannot read a column `s(...)`.
