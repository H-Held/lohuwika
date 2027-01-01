# 412 - `lohuwika live`: a slow look at the file shortens the 300 ms - Eval

## Setup

`cargo test --release --locked -p lohuwika-cli live_cmd::watch`

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | looks of 50 ms, new content in the first one | settled 300 ms after the end of that look or later; fails without the fix |
| C2 | R2 | negative | a look starts 290 ms after the content was found and ends after 340 ms | nothing settles in it |
| C3 | R1 | positive | `c1_the_lines_come_within_1_s`, unchanged, in CI on Windows | passes |

## Required tests

- `cargo test -p lohuwika-cli --test live_board`

## Done when

- All checks and required tests pass.
