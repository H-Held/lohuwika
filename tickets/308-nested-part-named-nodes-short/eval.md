# 308 - Bug: nested part with named nodes ignores `when_disabled = "short"` - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the part of the report, feature off | v(a) = 0 V as with list nodes |
| C2 | R2 | negative | the same with a part of 3 pins | E0042 exact |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
