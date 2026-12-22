# 244 - Bug: E1028 text has two lines on German Windows - Eval

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | unit test: error with the German text and `\r\n` in it | one line, one space at the break, ends with `(os error 10053)` |
| C2 | R1 | negative | same test with a text without line break | text unchanged |
| C3 | R2 | positive | `close_without_bye_is_a_lost_connection` on German Windows, 20 runs | 20 times ok; fails before the fix |
| C4 | R2 | negative | `git diff` of `crates/lohuwika-cli/tests/cosim.rs`; `lost_send_or_receive_takes_only_the_two_texts` | no diff; test ok (two lines are still refused) |

## Required tests

- all

## Done when

- All checks and required tests pass.
