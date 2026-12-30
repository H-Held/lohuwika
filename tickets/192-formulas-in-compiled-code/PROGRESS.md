# 192 - Progress

Updated: 2026-12-30 16:41 UTC

## State

R1 to R3 and R4 for `filt_l3` are done since 2026-12-26 (details: commit `d4d86cd3`,
`tickets/archive/192-formulas-in-compiled-code/SUMMARY.md`). Merged with `dev` on 2026-12-30.

## Next step

Full run, CI on Linux and Windows, merge.

## Decisions and assumptions

- 2026-12-30, Henry: no speed limit for `timer_l1`; 333 is dropped
  ([decision](../../decisions/closed/2026-12-26-192-timer-l1-speed.md)). He measured 1.08 times (`timer_l1`) and 1.47 times
  (`filt_l3`).
- 2026-12-30: merge with 358 and 359. Both environment switches stay (`LOHUWIKA_FORMULAS`, `LOHUWIKA_STEP`). The prototype of 359
  codes whole steps of linear circuits only; a circuit with formulas is not linear, so the two never meet in one step.
- 2026-12-30: `reduce.rs` (358) copies the formula of a source too. Without it formulas went back to the interpreter
  with `reduce=1`. New test `core/formula_tape::formulas_stay_in_the_loops_after_a_merge_of_elements`.

## Tests

| Command | Result |
|---|---|
| `cargo test --release -p lohuwika-core --test formula_tape --test reduce --test linexact` | 5, 21, 18 passed |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |

## Test changes

None. The helper of the unit tests in `formula.rs` wraps two functions in `Rc`, as 358 changed the type.
