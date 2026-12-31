# 401 - Value of a pulse without rise time at the start of a period - Eval

## Setup

`cargo test --release --locked -p lohuwika-core --lib`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | 500 periods, delay 0 and 1 ms, `at` at every start that `next_event` names | `high` |
| C2 | R1 | negative | just before the start (more than the tolerance), and after the last of a limited number of pulses | `low` |
| C3 | R2 | positive | `wifi` with `rise = 0`, 500 bursts | amplitude at every start |
| C4 | R1 | negative | the old formula | C1 fails |

## Required tests

- `cargo test -p lohuwika-core -p lohuwika-cli`

## Done when

- All checks and required tests pass.
