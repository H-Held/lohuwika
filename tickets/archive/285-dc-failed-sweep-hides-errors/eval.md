# 285 - A failed `.dc` sweep hides the errors of the points before - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | example of the goal | both errors, exit 1 |
| C2 | R1 | negative | failure at the first point | one error, text as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
