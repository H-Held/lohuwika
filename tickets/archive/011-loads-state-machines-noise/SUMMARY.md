# 011 - Summary

- Result: parts of kind `load` without a state machine run, with curves from CSV files. Each branch has
  a result column `s(<instance>.<branch>)`.
  Docs: [docs/api/library.md](../../../docs/api/library.md#loads-and-curves)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `8ba1c69`, `tickets/011-loads-state-machines-noise/PROGRESS.md`

## Decisions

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
| `cargo test --release -p lohuwika-cli --test loads` (all checks) | `15 passed; 0 failed` |
| `lohuwika library-test library` (C18) | `48 passed, 0 failed, 6 parts skipped, 0 parts without test` |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2217 passed 0 failed 16 ignored (batch of 085 219 064 150 011) |

## Test changes

- TC-011-1: three tests of `library_parts.rs`: loads without a state machine are simulated now.

## Open points

- `.meas` and `.probe` cannot read a column `s(...)`.
- A constant power load behind a weak supply can stay below `v_min` from a 0 V start; the docs say when.
