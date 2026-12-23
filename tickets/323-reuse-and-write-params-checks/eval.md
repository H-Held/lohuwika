# 323 - Bug: `--reuse` is ignored without `.tran`; `fit --write-params` is refused only after the fit - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `--reuse nofile.bin` with each of the other analyses | `--reuse needs a .tran analysis and excludes --cosim and --power`, exit 1 |
| C2 | R2 | negative | `--write-params nodir/x.toml` | exact error, no run of the fit, no file |
| C3 | R1 | positive | `--reuse` with `.tran` | as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
