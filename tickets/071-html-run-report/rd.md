# 071 - HTML report of a simulation run

- Status: in-progress
- Difficulty: medium (one self-contained HTML file, SVG plots, escaping)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/071-html-report
- Merge into: dev
- Needs: 055 (done)
- Related: 075 (trace HTML, same template), 060, 070
- Decision: none
- Version impact: Y

## Goal

One file to send to a colleague or attach to a CI run: what was simulated,
curves, checks, warnings. Opens offline in any browser.

## Requirements

- R1: `lohuwika run --report html <file>`: one HTML file, no external links,
  no JavaScript from the network. Size ≤ 5 MB for 20 signals × 100 000 points
  (curves reduced to max/min per pixel column, 2000 columns).
- R2: Content: netlist name, LoHuWiKa version, date (UTC), run time, analysis
  settings, check table with PASS/FAIL colours, rating violations (070 if
  merged), one SVG plot per signal group (`--report-signals v(out),i(R1)`, default: all node voltages up to 20).
- R3: Plot has axes with units, grid, legend.
- R4: Netlist text included, HTML-escaped.

## Edge cases and errors

- More than 20 signals without selection: first 20 plotted, note `20 of <n> signals shown; use --report-signals`.
- Signal in `--report-signals` unknown: `error E1015: --report-signals: unknown signal '<s>'`, exit 2.
- File errors: E1011 as in 055.

## Affected areas

- `crates/lohuwika-cli/src/report.rs` (HTML writer), template file, docs `docs/api/report.md`, `CHANGELOG.md`.

## Out of scope

- Interactive zoom (Studio does that). Trace log HTML (075).

## Decisions and assumptions

- 2026-12-21: E1012 is taken by the run report (netlist error without own code). Unknown signal gets E1015.
- 2026-12-09: SVG plots, no JS (assumed). Small inline JS allowed only for show/hide of sections.
