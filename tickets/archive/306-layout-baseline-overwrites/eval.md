# 306 - Bug: `lohuwika layout --save-baseline` replaces files elsewhere and the baseline of another board - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | group `x/../../../victim`, `--save-baseline` | E0705 exact, `victim.json` unchanged |
| C2 | R1 | positive | group with a normal name | baseline as before |
| C3 | R2 | negative | second board in the same folder, `--save-baseline` | exact error, first baseline unchanged |
| C4 | R3 | negative | second board, `--compare` | exact error |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
