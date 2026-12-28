# 331 - Netlists take `K` (coupled inductors) and `F` (current-controlled current source) - Eval

## Setup

`cargo build --release`. `k.cir`:

```
* k
V1 a 0 PULSE(0 1 1u 10n 10n 5u 20u)
La a 0 10u
Lv b 0 10u
R1 b 0 50
K1 La Lv 0.2
.tran 10n 20u
.end
```

`f.cir`:

```
* f
V1 a 0 1
Vs a m 0
R1 m 0 1k
F1 0 b Vs 2
R2 b 0 1k
.tran 1u 10u
.end
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika run k.cir -o k.csv` | `v(b)` right after the edge at 1 us is 0.2 V within 2 % |
| C2 | R1 | negative | `K1 La Lv 1.5`, then `K1 La Lx 0.2` | exit code 1, message with file, line and `k1` |
| C3 | R2 | positive | `lohuwika run f.cir -o f.csv` | `v(b)` = 2.0 V within 0.1 % |
| C4 | R2 | negative | `F1 0 b Vx 2` | exit code 1, message with file, line and `f1` |
| C5 | R3 | positive | comparison with the golden CSV of ngspice | within 1 % |
| C6 | R3 | negative | the same comparison with `K1 La Lv 0.4` | fails |
| C7 | R4 | positive | `cargo test --workspace` | all pass |
| C8 | R4 | negative | `git diff --stat` on the golden data of old netlists | empty |

## Required tests

- New tests for `K` and `F`, each with a valid and an invalid netlist.
- `cargo test -p lohuwika-spice`

## Done when

- All checks and required tests pass.
