# 258 - Kelvin check: depth of the tap is wrong for bent tracks and lower layers - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | track end 0.6 mm inside of the pad, limit 0.5 mm: one piece, two pieces, arc | `kelvin_tap_position` three times, depth 0.6 mm |
| C2 | R2 | positive | through-hole shunt, tracks 0.1 mm inside, front and back | both ok, depth 0.1 mm |
| C3 | R3 | negative | two net ties on one pad, none on the other | comment line, no `sense` with two ends of one pad |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
