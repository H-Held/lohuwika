# 336 - Monte Carlo and worst case of library part parameters - Eval

## Setup

```sh
cargo build --workspace --release
L=library
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `generic_led_strip` with `.tol Xstrip.length 10`, `lohuwika run --library $L --mc 20 --seed 1` | 20 runs; every `length` inside 10 % and inside `[min, max]` of the part |
| C2 | R1 | negative | `.tol Xstrip.nosuch 10`; `.tol Xstrip.length 100` | exact codes and texts; no run |
| C3 | R2 | positive | project file with `items = [{ param = "strip.length", percent = 10 }]`, `n = 20`, `seed = 1` | output equals C1 byte for byte |
| C4 | R2 | negative | `param` of a `boolean` parameter | exact code and text from `lohuwika check-project` |
| C5 | R3 | positive | run 3 of C1: netlist with the drawn `length` written by hand | CSV equal byte for byte |
| C6 | R4 | negative | `integer`, `enum`, not `adjustable` parameter | each its exact code and text |

## Required tests

- New tests of this ticket; `crates/lohuwika-cli/tests/tolerance.rs`; `crates/lohuwika-cli/tests/project_sidecar.rs`.

## Done when

- All checks and required tests pass. `docs/api/tolerance.md` and `docs/api/project.md` updated.
