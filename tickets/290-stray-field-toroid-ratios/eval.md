# 290 - Stray field: reach the toroid ratios of the notes - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | Drum unshielded and toroid at the same place, victim as in the decision (C1 of 110) | ratio 40 to 160 |
| C2 | R1 | positive | Toroid, `winding_return` outside and top (C21 of 110) | outside / top > 10 |
| C3 | R1 | negative | The two variants swapped | the test detects the ratio below 1 and fails |
| C4 | R2 | positive | Parts without the new data | same voltages as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
