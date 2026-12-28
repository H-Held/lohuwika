# 320 - Bug: `lohuwika mech modal --png-dir` can replace its config and its JSON - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | both commands of the report | exact error, exit 2, files unchanged |
| C2 | R1 | positive | `--png-dir` in an own folder | images and JSON as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
