# 272 - `lohuwika emi`: shortest documented period is refused - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the shortest period that message and docs name | accepted |
| C2 | R1 | negative | 1 % shorter | E1353 with the exact text |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
