# 328 - Coupled inductors saturate: `l_vs_current` with `coupling` - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | one winding driven, the other open, and both driven | currents as calculated by hand from the flux |
| C2 | R2 | positive | closed cycles with k = -1, -0.6, 0.6, 1 | net energy 0 within the tolerance of the run |
| C3 | R3 | negative | coupled part without a table | bytes as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
