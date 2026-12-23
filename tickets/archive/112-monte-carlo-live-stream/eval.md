# 112 - Monte Carlo live stream - Eval

## Setup

`cargo build --release --locked`. RC low pass with `.tol R 5` and `.tol C 10`,
`.meas` of the −3 dB frequency, one `.check`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R5 | positive | `--mc 200 --live stdout` | first line `hello` with `live_version` 1, then 200 `mc_run` lines |
| C2 | R1 | negative | run without `--live` | output byte-identical to 063 output |
| C3 | R2 | positive | parse each `mc_run` | values, meas, checks present; seeds reproduce the run |
| C4 | R3 | positive | 200 runs, stats lines | at least one intermediate `mc_stats`, `done` rising, 20 bins |
| C5 | R4 | positive | compare final `mc_stats` with `--mc` text output | equal values |
| C6 | R4 | negative | test helper: corrupt one run value | final stats differ, test detects it |
| C7 | R6 | positive | TCP reader that reads nothing for 2 s | total run time within 10 % of the run without reader; notice with dropped count |
| C8 | R1 | negative | `--live tcp:10.0.0.5:9000` | exit 2, `error E1411: --live tcp accepts only 127.0.0.1 or ::1` |
| C9 | R1 | negative | port already in use | exit 1, `error E1410: cannot open live port 9000: ...` |
| C10 | R1 | negative | `--live stdout` without `--mc` | exit 2, `error E1412: --live needs --mc or --step` |
| C11 | R5 | positive | link check `docs/api/live.md` | all links valid |
| C12 | R5 | negative | temp copy with a broken link | link check fails and names it |
| C13 | R3 | negative | 1 run only | one final `mc_stats`, σ = 0, no division error |
| C14 | R2 | negative | run that fails to converge | its `mc_run` line has `checks` all `fail` and an `error` field with the engine code; stream continues |
| C15 | R6 | negative | TCP reader reads everything | no dropped-lines notice |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
