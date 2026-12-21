# 071 - HTML report of a simulation run - Eval

## Setup

`cargo build --release --locked`. Browser for C6.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `run rc_check_pass.cir --report html r.html` | file exists, grep finds no `http://` or `https://` in `src=`/`href=` |
| C2 | R1 | positive | 20 signals × 100 000 points | file ≤ 5 MB |
| C3 | R2 | positive | open file, read text | netlist name, version, check table with `PASS` |
| C4 | R2 | negative | failing check | row shows `FAIL`, exit 3 unchanged |
| C5 | R4 | negative | netlist comment `<script>alert(1)</script>` | appears escaped as text, no `<script>alert` in file |
| C6 | R3 | positive | open in browser, screenshot | axes, units, legend visible |
| C7 | - | negative | `--report-signals v(nope)` | exit 2, `error E1015: --report-signals: unknown signal 'v(nope)'` |
| C8 | - | positive | 30 node voltages, no selection | note `20 of 30 signals shown; use --report-signals` |
| C9 | R1 | negative | grep `<script src=` and `<link href=http` | none |
| C10 | R3 | negative | plot of `i(R1)` | y axis unit `A`, not `V` |
| C11 | R4 | positive | report of `rc.cir` | netlist text present |

## Required tests

- `all`

## Done when

- All checks pass.
