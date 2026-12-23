# 260 - Part limits: false violations at 0 and in unused branches, `.dc` checks no curve range - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | limit `min = 0`, pin tied to ground through 1 kOhm | no violation |
| C2 | R1 | negative | 1 mV below | E1470 |
| C3 | R2 | positive | `V(p, n) > 4 ? 0.1 : curve(V(p, n))` at 5 V, data up to 4 V | no violation |
| C4 | R2 | negative | same without the condition | E1470 |
| C5 | R3 | negative | `.dc` beyond the data | E1470, exit code 3 |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
