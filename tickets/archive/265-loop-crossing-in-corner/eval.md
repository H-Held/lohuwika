# 265 - `layout loops`: loop that crosses itself in a corner gets area 0 - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | negative | pads (0,0) (5,5) (10,10) (10,0) (0,10), limit 20 mm2 | 50 mm2, warning, finding `loop_area` |
| C2 | R1 | negative | same without the middle pad in the list, tracks through it | routed area 50 mm2, finding `loop_area` |
| C3 | R3 | positive | way that goes to a corner and back the same way | area as before, no warning |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
