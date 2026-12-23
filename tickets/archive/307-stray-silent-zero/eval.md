# 307 - Bug: `layout stray` and `loops` give 0 or too small values without a message - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `generic_inductor_coupled` as in the report | about 22147 uV |
| C2 | R2 | negative | part with a gap without `l_vs_current` | exact warning |
| C3 | R3 | negative | the three CSV files with `stray` and `loops` | E0712 exact, exit 1 |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
