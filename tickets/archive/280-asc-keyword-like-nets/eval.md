# 280 - `import asc`: nets like `vol_p` in `E` and `G` lines are taken for keywords; E0209 twice - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | both texts of the goal | expected lines |
| C2 | R2 | negative | keyword forms of `E` and `G` | same netlist as before |
| C3 | R3 | negative | part with a variable `state` | E0209 exactly once, exit code 1 |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
