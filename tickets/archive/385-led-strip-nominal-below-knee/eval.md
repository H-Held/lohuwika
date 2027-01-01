# 385 - Bug: `generic_led_strip` feeds in power when `v_nominal` is below `v_knee` - Eval

## Setup

`cargo build --release --locked`. Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | the example above, and `v_nominal` equal to `v_knee` | exit code 1, the limit is named, no table |
| C2 | R2 | positive | default values and `v_nominal` a little above `v_knee` | current above 0, same bytes as before for the default values |

## Required tests

- Limit tests of `generic_led_strip`; its exception in the balance of 384 is removed.

## Done when

- All checks and required tests pass.
