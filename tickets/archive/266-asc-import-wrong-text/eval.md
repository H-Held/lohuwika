# 266 - `.asc` import: models of included files, net names like `3p3`, comments, `4K7` - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `.inc my.lib` with `.model D D(Is=1e-6 N=1)`, 1 mA | 0.1786 V, no added model |
| C2 | R1 | positive | same without the `.inc` | default model as before |
| C3 | R2 | negative | net `1p8`, `V=V(1p8)*2`; `.meas tran x max V(3p3)` | names unchanged, 3.6 V |
| C4 | R3 | positive | `.tran 1m ; short run` | stop 1 ms |
| C5 | R4 | positive | `4K7` in an element line, an `X` parameter, a `.model` | 4.7k |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
