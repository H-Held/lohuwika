# 295 - Bug: `lohuwika-libcheck` accepts braces in `expr`, the engine does not - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | The example | exact code and text |
| C2 | R1 | positive | Same without braces; `lohuwika-libcheck check library/` | accepted, as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
