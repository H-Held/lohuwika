# 333 - `timer_l1` 1.3 times faster - Eval

## Setup

Release build, `lohuwika run --threads 1 --timing --record none`, base: `dev` before the
merge of 192 (`bf16953a`).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `solve_s` of `timer_l1`, median of 5 against the base | at least the number of the decision |
| C2 | R1 | negative | every node against the general solver | within 163 R3; a deliberately wrong device derivative in a temporary copy fails the check |

## Required tests

- `cargo test --release -p lohuwika-cli --test formula_loops`; all tests

## Done when

- All checks and required tests pass.
