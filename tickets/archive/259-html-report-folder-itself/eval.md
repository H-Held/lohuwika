# 259 - HTML report shows a folder named in a message itself - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `--library <folder without library.toml> --report html` | page holds only the last part of the folder |
| C2 | R1 | positive | folder whose name only starts with the listed one | text unchanged |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
