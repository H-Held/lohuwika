# 256 - Cache hit with `--save` gives wrong ratings and curves - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | rated resistor over its limit, `--ratings strict --save "v(out)"`, fresh, from the cache, with `--reuse` | three times E1090 and exit code 3 |
| C2 | R1 | positive | the same with `--report html` | three times the same curves |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
