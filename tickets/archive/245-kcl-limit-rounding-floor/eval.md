# 245 - KCL invariant limit below the rounding floor - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | `cargo test -p lohuwika-core --release --test invariants kcl` | all pass, 0 ignored |
| C2 | R3 | negative | `... --test invariants kcl_detects_flipped_current` | checker error starts `KCL:` for `rlc`, `diode_bridge`, `ideal_switch` |
| C3 | R4 | positive | limit in `limits.txt`, `README.md`, `docs/TESTING.md` | as decided, same in all three |
| C4 | R4 | negative | `grep -rn 'LoHuWiKa#245' crates/lohuwika-core/tests/invariants.rs` | no hit |

## Required tests

- All fast tests.

## Done when

- All checks and required tests pass.
