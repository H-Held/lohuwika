# 025 - MCP simulation tools - Eval

## Setup

Example project from INT-01 (RC low-pass) with a sidecar file with 2 tests, one
that passes, one that fails. Real `lohuwika` build of `dev`. MCP test client.
Session `--allow read,simulate`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `sim_run` transient | run id, status `finished`, summary has the number of points |
| C2 | R1 | negative | project with a floating node | `status: failed`, LoHuWiKa error text unchanged, exit code shown; tool result is not a protocol error |
| C3 | R2 | positive | `sim_read_waveform` of `v(out)`, `max_points` 500 | at most 500 points; first and last time equal the run's |
| C4 | R2 | negative | `signal` `v(nope)` | `signal 'v(nope)' not found; signals: ...` |
| C5 | R2 | negative | `max_points` 50000 | `max_points must be at most 20000` |
| C6 | R3 | positive | `sim_run_tests` | 2 results: one `pass`, one `fail` with measured and expected value |
| C7 | R3 | negative | `filter` that matches nothing | empty list and `matched 0 tests`; not an error |
| C8 | R4 | positive | start a long run, `sim_stop` | status `stopped` within 5 s; no `lohuwika` process left |
| C9 | R4 | negative | `sim_stop` on a finished run | `run '<id>' is not running` |
| C10 | R5 | positive | run of more than 60 s | immediate answer with `running`; `sim_status` shows percent |
| C11 | R5 | negative | `sim_status` with unknown id | `unknown run id '<id>'` |
| C12 | R6 | positive | compatible `lohuwika` | run starts |
| C13 | R6 | negative | stub `lohuwika` with api `9.0` | `component incompatible: incompatible versions: ...`; no process started |
| C14 | R1 | negative | SHA-256 of all KiCad files before and after C1 to C6 | equal |
| C15 | R1 | negative | session `--allow read` calls `sim_run` | `permission denied: tool sim_run needs level simulate, session has read` |

## Required tests

- `cargo test -p lohuwika-mcp`, plus all fast tests.

## Done when

- All checks and required tests pass.
