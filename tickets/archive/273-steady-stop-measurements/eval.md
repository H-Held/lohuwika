# 273 - `--steady-stop`: measurements after the early end are invented, `.check` passes - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | negative | source with a pulse at 50 ms, settled at 7 ms, `at=90m` and `from=60m to=100m`, all ways of `--record` | measurement fails, exit code 3 |
| C2 | R1 | positive | `at=2m` and window `from=1m to=5m` | same values as the full run |
| C3 | R2 | negative | `.tran 10u 60m 30m` | rows from 30 ms on |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
