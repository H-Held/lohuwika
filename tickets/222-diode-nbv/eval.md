# 222 - Diode `nbv` - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | `cargo test -p lohuwika-cli --release --test diode_nbv` | 21 points ≤ 1e-6 vs ngspice CSV |
| C2 | R2 | negative | checker fed curve computed with `n` instead of `nbv` | rejected |
| C3 | R3 | positive | `cargo test --workspace --release` | golden 73/73, all pass |
| C4 | R3 | negative | `git diff origin/dev -- engine-golden` | empty |
| C5 | edge | negative | `nbv=0` | exit 1, `E0545 diode <model>: nbv must be > 0` |
| C6 | R4 | positive | SPEC and README | `nbv` listed |
| C7 | R4 | negative | docs link test with broken link in temp copy | fails |
| C8 | R1 | negative | model without `nbv` vs model with `nbv = n` | identical curve (default really is `n`) |

## Required tests

- All fast tests.

## Done when

- All checks pass.
