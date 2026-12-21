# 222 - Diode `nbv` - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | `cargo test -p lohuwika-cli --release --test diode_nbv` | 21 points ≤ 1e-6 vs ngspice CSV |
| C2 | R2 | negative | checker fed the curve of the same model (`n` = 2, no `nbv`) computed with `nbv` = 1 | rejected |
| C3 | R3 | positive | `cargo test --workspace --release` | golden 73/73, all pass; only tests of models with `n` != 1 and `bv` may change, listed under "Test changes" |
| C4 | R3 | negative | `git diff origin/dev -- engine-golden` | empty |
| C5 | edge | negative | `nbv=0` | exit 1, `E0545 diode <model>: nbv must be > 0` |
| C6 | R4 | positive | part with `nbv = 2` vs netlist model `nbv=2`; SPEC and README | identical curves; `nbv` listed |
| C7 | R4 | negative | docs link test with broken link in temp copy | fails |
| C8 | R1 | negative | model with `n=2` `bv=5`: without `nbv` vs `nbv=1` vs `nbv=2` | without equals `nbv=2` and differs from `nbv=1` |

## Required tests

- All fast tests.

## Done when

- All checks pass.
