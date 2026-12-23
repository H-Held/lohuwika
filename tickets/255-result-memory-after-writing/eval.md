# 255 - Many runs: a result keeps its memory after its place is free - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | result that looks at the places when it is dropped | its place is still taken |
| C2 | R2 | positive | tests `many_runs`, `step` | pass, same output |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
