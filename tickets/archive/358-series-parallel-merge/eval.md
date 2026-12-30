# 358 - Merge resistors in series and capacitors in parallel before a transient - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `cargo test --release -p lohuwika-spice --test spice_import reduce` | `reduce=1` on; `reduce=0` and no option off |
| C2 | R1 | negative | same | `reduce=2`, `yes`, `-1`: `x.cir:5: error: .options reduce: expected 0 or 1` |
| C3 | R1 | negative | `cargo test --release -p lohuwika-core --test golden` | golden data unchanged |
| C4 | R2 | positive | `cargo test --release -p lohuwika-cli --test reduce step` | every step merges its own values |
| C5 | R3 to R6 | positive | `cargo test --release -p lohuwika-core --test reduce` | tests `merges_*`: exact notice, same columns, results agree |
| C6 | R3 to R5 | negative | same | tests `stays_*`: one per forbidden case, exact notice, bits of the run without the pass |
| C7 | R7 | negative | same | `other_analyses_do_not_change` |
| C8 | R8 | positive | `cargo test --release -p lohuwika-cli --test reduce` | notice on standard error |
| C9 | R9 | positive | C5 | `merges_with_fixed_steps_within_the_rounding_bound` |
| C10 | R10 | positive | `python scripts/bench/reduce/bench.py target/release/lohuwika` | table in `docs/api/reduce.md` |

## Required tests

- `lohuwika-core`: `reduce`, `golden`, `compiled_parts`
- `lohuwika-spice`: `spice_import`
- `lohuwika-cli`: `reduce`, `linexact`, `test_pairs`

## Done when

- All checks and required tests pass.
