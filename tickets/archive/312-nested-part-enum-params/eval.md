# 312 - Bug: a nested part cannot get a word for an `enum` or `string` parameter - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | nested part with `mode = "fast"` | same result as the part on an `X` line with `mode=fast` |
| C2 | R2 | negative | `mode = "fats"` | exact code, message and place in libcheck; exact error in the run |
| C3 | R3 | negative | constant value above `max` | exact code and place in libcheck |
| C4 | R4 | positive | `r = "{r_outer * 2}"` in the form the format allows | as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
