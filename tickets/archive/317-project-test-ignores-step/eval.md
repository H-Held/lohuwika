# 317 - Bug: `lohuwika test` ignores `.step` and says PASS - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `step.cir` of the report | no PASS: the step 9k fails with its value, or the exact error |
| C2 | R1 | positive | the same with limits that all steps meet, or without `.step` | PASS |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
