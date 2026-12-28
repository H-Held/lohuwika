# 321 - Bug: a run with any library part keeps all rows in RAM; `--record checks` misses a net at ground - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | long run with `generic_resistor`, peak memory and bytes of the result | memory as without a library part, result equal to before |
| C2 | R2 | negative | the same with a part with `[power]` | as documented, same result |
| C3 | R3 | positive | `--record checks` with `.meas` on `x1.t_rise` | column with 0 |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
