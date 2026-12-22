# 088 - Trace record of the CLI matches what the command did (`detail`, tool name, `result_bytes`) - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `--detail summary --detail full` | record `detail` `full` |
| C2 | R1 | negative | `--detail full --detail summary` | record `detail` `summary` |
| C3 | R2 | negative | `lohuwika --trace d --version x` | exit 2, record tool not `version` |
| C4 | R2 | positive | `lohuwika --trace d --version` | record tool `version` |
| C5 | R3 | positive | same call with and without `store_results` | equal `result_bytes`, equal to stdout length |

## Required tests

- `all`

## Done when

- All checks pass, all existing tests unchanged and green.
