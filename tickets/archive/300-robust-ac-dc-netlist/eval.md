# 300 - Bug: `lohuwika robust` runs a transient for `.ac` and `.dc` netlists - Eval

## Setup

```sh
cargo build --release --locked
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `gain.cir` of the report: `.ac` with `.check gain min=-3`, gain is -35.96 dB | not exit 0: either the baseline fails as in `run`, or the exact error |
| C2 | R1 | negative | the `.dc` example of the report | the same |
| C3 | R2 | positive | a `.tran` netlist | same report as before |

## Required tests

- Tests of the affected crates.

## Done when

- All checks and required tests pass. One new test fails without the fix.
