# 294 - Bug: library files accept `nan`, `inf` and `1e999` as values - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `nan`, `inf`, `-inf`, `1e999`, `"1e308 kV"` in each kind of value | exact code and text, file and line |
| C2 | R1 | positive | `1e300`, `-0.0`, smallest number | accepted |
| C3 | R2 | positive | `lohuwika-libcheck check library/` | as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
