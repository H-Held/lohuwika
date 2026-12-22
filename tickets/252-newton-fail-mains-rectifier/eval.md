# 252 - Bug: Newton fails in a mains rectifier with an inductor and default diodes - Eval

## Setup

`cargo build --release --locked`. Netlists of `rd.md` in `crates/lohuwika-cli/tests/data/regress_252/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | run the netlist, also with `--max-step 1u` | exit 0, end time 30 ms |
| C2 | R1 | positive | compare peak and mean of `i(l1)` with the variant `cjo=100p` | within 1 % |
| C3 | R2 | positive | variant with load current | exit 0, end time 30 ms |
| C4 | R1 | negative | run C1 with the engine before the fix | exit 1, `Newton iteration failed` |
| C5 | R4 | positive | golden data and all tests | all pass, no expected value changed |
| C6 | R4 | negative | circuit without a solution (test of 169) | exit 1, message unchanged |

## Required tests

- `all`

## Done when

- All checks pass.
