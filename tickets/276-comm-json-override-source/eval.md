# 276 - `comm check --json` names the data sheet as source of an own limit - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | own limit 5 %, `--json` | source is the project file with its reason, not verified |
| C2 | R1 | positive | no own limit | as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
