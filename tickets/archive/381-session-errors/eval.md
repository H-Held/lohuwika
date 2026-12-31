# 381 - Bug: `lohuwika session` answers notifications, uses snapshot ids twice, ends on a wrong `stop` - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | correct input of R1 | exactly the result of R1 |
| C2 | R1 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C3 | R2 | positive | correct input of R2 | exactly the result of R2 |
| C4 | R2 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C5 | R3 | positive | correct input of R3 | exactly the result of R3 |
| C6 | R3 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C7 | R4 | positive | correct input of R4 | exactly the result of R4 |
| C8 | R4 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C9 | R5 | positive | correct input of R5 | exactly the result of R5 |
| C10 | R5 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C11 | R6 | positive | correct input of R6 | exactly the result of R6 |
| C12 | R6 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C13 | R7 | positive | correct input of R7 | exactly the result of R7 |
| C14 | R7 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C15 | R8 | positive | correct input of R8 | exactly the result of R8 |
| C16 | R8 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C17 | R9 | positive | correct input of R9 | exactly the result of R9 |
| C18 | R9 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C19 | R10 | positive | correct input of R10 | exactly the result of R10 |
| C20 | R10 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |
| C21 | R11 | positive | correct input of R11 | exactly the result of R11 |
| C22 | R11 | negative | the wrong input, or the old code | refused with the exact text, or the test fails with the old code |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Z).
