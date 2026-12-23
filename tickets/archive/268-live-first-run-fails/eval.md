# 268 - `--live`: no statistics when the first run cannot be built - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | negative | `.step param r list 0 1k 2k` with an invalid run 1 | run 1 `{"m":"fail"}`, statistics of `m`, yield 0.667 |
| C2 | R2 | positive | all runs valid | same lines as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
