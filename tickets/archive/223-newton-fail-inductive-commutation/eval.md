# 223 - Newton failure at inductive commutation - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `ls crates/lohuwika-cli/tests/data/regress_223/` | K1–K4 netlists and the part library |
| C2 | R2 | positive | `cargo test -p lohuwika-cli --release --test regress_223 -- speed_medium` | K1–K4 exit 0, each ≤ 60 s |
| C3 | R2 | negative | same test on `origin/dev` before the fix | fails with the Newton or step-count message (bug reproduced) |
| C4 | R3 | positive | `.meas` values of K1 vs the table in `repro/ERGEBNIS.md` | `iled` 1.120 A, `vdsmax` 24.90 V, `vgmax` 11.69 V, each ≤ 1 % |
| C5 | R3 | negative | checker fed value + 2 % | rejected |
| C6 | R4 | positive | `SUMMARY.md` | cause named |
| C7 | R5 | positive | diagnostic variants | exit 0 |
| C8 | edge | negative | tests of 169 and 170 negative cases | still pass (unsolvable circuits still fail with message) |
| C9 | R1 | negative | `lohuwika-libcheck check` on the copied library | exit 0 (repro parts are valid, bug is not in the files) |
| C10 | R4 | negative | revert the fix in a temp branch | C2 fails again (cause in SUMMARY is the real one) |
| C11 | R5 | negative | diagnostic variants on `origin/dev` before the fix | fail as described in rd.md |

## Required tests

- all

## Done when

- All checks pass.
