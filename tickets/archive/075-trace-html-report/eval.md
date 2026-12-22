# 075 - Trace log as HTML page - Eval

## Setup

`cargo build --release --locked`. Trace test data of 045.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `trace stats data --html s.html` | numbers in page equal `--json` output |
| C2 | R2 | positive | `trace compare old new --html c.html --fail-above 10` with one tool +20 % | that row marked, exit code same as without `--html` |
| C3 | R2 | negative | same with `--fail-above 50` | no row marked, exit 0 |
| C4 | R3 | negative | tool name `<b>x</b>` in trace | shown escaped |
| C5 | R3 | positive | grep for `http` in `src`/`href` | none |
| C6 | - | negative | output path in missing dir | exit 1, `error E1013: cannot write ...` |
| C7 | - | positive | empty trace file | page has `no calls in trace`, exit 0 |
| C8 | R1 | negative | `trace stats data --html` without path | exit 2, usage error `option --html needs a file name` |

## Required tests

- `all`

## Done when

- All checks pass.
