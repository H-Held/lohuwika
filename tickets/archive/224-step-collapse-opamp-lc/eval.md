# 224 - Step collapse opamp + LC - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `ls crates/lohuwika-cli/tests/data/regress_224/` | 2 netlists and parts |
| C2 | R2 | positive | `cargo test -p lohuwika-cli --release --test regress_224 -- speed_medium` | both reach 80 ms in ≤ 60 s; exit 0, or 3 with only `m_vled` failed |
| C3 | R2 | negative | same test on `origin/dev` before the fix | `maximum step count 4000000 exceeded` (bug reproduced) |
| C4 | R3 | positive | `i(vmess)` at 80 ms | 0.1029 mA and 1.0029 mA, each ≤ 1 % |
| C5 | R3 | negative | checker fed value + 2 % | rejected |
| C6 | R4 | positive | `SUMMARY.md` | cause named |
| C7 | R1 | negative | `lohuwika-libcheck check` on the copied library | exit 0 |
| C8 | R4 | negative | revert the fix in a temp branch | C2 fails again |

## Required tests

- all

## Done when

- All checks pass.
