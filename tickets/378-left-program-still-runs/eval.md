# 378 - A program left behind by `kicad-cli` still ran once - Eval

## Setup

Linux. All unit tests of `lohuwika-mcp`, built once, 4 processes at a time.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | the reason in `SUMMARY.md` | a run or a small program shows it |
| C2 | R2 | positive | 200 runs, 4 at a time | the test passes in all |
| C3 | R3 | negative | `finish` does not kill the group | the test fails |

## Required tests

- `cargo test -p lohuwika-mcp`

## Done when

- C1 to C3 pass.
