# 216 - Charge models - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R4 | positive | test part `q = C*v` vs linear C, `cargo test -p lohuwika-cli --release --test charge linear_equivalent` | \|a−b\| ≤ 1e-9·\|b\| + 1e-12 at every point |
| C2 | R1 | negative | part `charge` without `q`, `lohuwika-libcheck check` | exit 1, `E0501 charge element <name>: missing q`, file unchanged |
| C3 | R2 | positive | `... --test charge ddt_in_part` (`i = C*ddt(V(a,b))`) | equals linear C ≤ 1e-9 |
| C4 | R2 | negative | netlist with `.param p={ddt(1)}`, `lohuwika run` | exit 1, `E0500 ddt() is only allowed in part expressions` |
| C5 | R3 | positive | `... --test charge conserves_charge`: `c0` = 1 nF, `k` = 1 nF/V², sine 2 V, fixed step T/50, `method=trap`, `reltol=1e-6` | at every accepted point from t1, \|∫i dt − Δq(v)\| ≤ 1e-12 C over 100 periods |
| C6 | R3 | negative | same checker fed the current `C(v)·ΔV/Δt` computed from the same voltages | rejected (error above 1e-12 C) |
| C7 | R5 | positive | `... --test charge miller_plateau` | plateau = Qgd/I ± 1 % |
| C8 | R5 | negative | same with Qgd = 0 | no plateau (< 1 % of reference length) |
| C9 | edge | positive | `q = c*abs(v)` through 0 V | run finishes, no NaN in output |
| C10 | R6 | positive | docs link test | passes, SPEC has `charge` and `ddt` |
| C11 | R6 | negative | docs test with broken link in temp copy | fails |
| C12 | R4 | negative | checker fed linear-C result with C × 1.001 | rejected |

## Required tests

- All fast tests. `cargo test -p lohuwika-core --release --test golden`.

## Done when

- All checks pass, golden 73/73 unchanged.
