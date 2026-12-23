# 309 - Bug: `lohuwika-libcheck` misses errors in nested parts, `[power]`, test elements and features - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | the three values of the report | exact code, message, line |
| C2 | R2 | negative | `I(X1)` | exact error in libcheck |
| C3 | R3 | negative | `nodes = ["p", "p"]` | exact error |
| C4 | R4 | negative | `c = true` | E0006 exact |
| C5 | R5 | negative | the feature list | exactly one error |
| C6 | R6 | positive | `lohuwika-libcheck check --deny-warnings library/` | 0 errors, 0 warnings |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
