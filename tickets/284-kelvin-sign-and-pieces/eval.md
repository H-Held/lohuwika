# 284 - Kelvin: wrong sign with `--dc` for a turned measuring part; tap depends on pieces; `--save-config` in a failed call - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | both boards of 1 | 20.75 % twice |
| C2 | R2 | negative | 400 random boards, three random cuts each | no difference |
| C3 | R3 | negative | call of 3 | exit 2, E0704, no config file |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
