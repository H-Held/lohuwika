# 319 - Bug: `[[tests]]` of parts accept wrong units, an empty `expect` and tests that can only fail - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | the three tests of B5 | E0031 exact |
| C2 | R2 | negative | `expect = []` | exact error |
| C3 | R3 | negative | the four tests of B10 | exact codes |
| C4 | R4 | positive | `check --deny-warnings library/` | 0 errors, 0 warnings |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
