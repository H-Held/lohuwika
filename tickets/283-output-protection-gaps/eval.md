# 283 - An output still replaces an included file, a CSV or a config with the old name - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | example 1 with `--mc` and `.step`, include and library CSV | exit 2, exact text, file unchanged |
| C2 | R2 | negative | example 2 | exit 2, exact text, no file written |
| C3 | R3 | negative | example 3 for `layout`, `mech`, `route` | exit 2, exact text, file unchanged |
| C4 | R1 | positive | `-o <dir>/` two times | second run replaces the files of the first |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
