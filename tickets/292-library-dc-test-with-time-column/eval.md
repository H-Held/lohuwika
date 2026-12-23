# 292 - Bug: library test with `analysis = "dc"` compares a time column with the sweep - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `dc` with `time[ms]`; `tran` with `v[V]` first | exact code and text, file and line |
| C2 | R1 | positive | `dc` with `v[mV]`, `tran` with `time[us]` | PASS, converted units |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
