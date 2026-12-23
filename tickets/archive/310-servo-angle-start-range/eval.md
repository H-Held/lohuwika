# 310 - Bug: `generic_servo_hobby` accepts `angle_start` above `angle_range` - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `angle_start=300` | E1472 exact, exit code as for the other pairs |
| C2 | R1 | positive | `angle_start=180`, `angle_range=180` | starts at 180 degrees |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
