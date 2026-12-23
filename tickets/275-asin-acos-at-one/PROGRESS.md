# 275 - Progress

Updated: 2026-12-23 03:15 UTC

## State

`asin` and `acos` in part files have a value and a finite derivative at 1 and -1. An x above 1 counts as 1,
  below -1 as -1 (`library/SPEC.md`, 15.3).
Code, tests and docs are complete.

## Next step

Review, full run, merge.

## Decisions and assumptions

- 2026-12-23: `1 - x^2` gets the lower limit 1e-40 with `max` in the formula. Reason: for |x| < 1 it is at least 1.1e-16, so values and derivatives inside stay bit-identical; the evaluator and all other functions are untouched.
- 2026-12-23: the derivative at 1 and -1 is 1e-20, practically 0. Reason: the true one is infinite; 0 fits to the constant value outside.
- 2026-12-23: |x| > 1 is limited. Reason: before, the value was not a number and the run stopped; rounding just above 1 must not stop a run.

## Ideas

None.

## Rejected approaches

- own opcodes for `asin` and `acos`: changes the evaluation for all, for no gain here.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-spice`, fast tests | 280 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test loads --test library_parts --test part_limits --test signal_state_limit --test test_pairs --test site --test docs_commands`, fast tests | 110 passed; 0 failed |
| C1, C2: `loads::asin_and_acos_of_a_voltage_at_and_beyond_one`; C3: `asin_and_acos_inside_are_unchanged` | passed |
| both new negative tests without the fix | fail, as wanted: `derivative NaN` and `MNA has NaN or infinite coefficients` |
| clippy, whole workspace; `cargo fmt --all --check` | clean |

## Test changes

None, only new tests.

## Open problems

- Values just inside of 1 have a derivative up to about 5e7, as before. A circuit that settles there can need more iterations; this was tested only at 1 V behind a resistor.
- A part that used `asin` outside of -1 to 1 by mistake no longer stops the run.
