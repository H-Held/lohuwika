# 195 - Recording only the signals of the checks, and a time window - Eval

## Setup

Release build, `CARGO_TARGET_DIR` of its own, idle machine for timings.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | divider with `.meas vmid`, `--record checks` | header `time,v(mid)`, values equal to the full run |
| C2 | R1 | negative | `--record checks` without `.meas` | exit 2, E1071 |
| C3 | R2 | positive | `--window 1m,2m` | first row time >= 1m, last <= 2m, measurements equal to full run |
| C4 | R2 | negative | `--window 2m,1m` | exit 2, E1072 |
| C5 | R3 | positive | longest suite50 netlist | bytes and RSS lower than `--record all` (table in SUMMARY) |
| C6 | R2 | negative | `--window` equal to the whole `.tran` time | output byte-identical to the run without `--window` |
| C7 | R3 | negative | netlist with at least 100 columns, one `.meas`, `--record checks`: peak RSS | lower than `--record all` by at least half the size of the full table (building the full table and dropping columns at the end fails) |
| C8 | R4 | positive | `.step`, `--mc 5`, `--wc` with `--record checks --format bin` | only the measured columns, values equal to the full run |
| C9 | R4 | negative | `--mc 5 --record checks` without `.meas`; `--save v(mid) --record checks` | exit 2 with E1071; usage error `--save cannot be used with --record checks` |

## Required tests

- `all`; suite50 `same` against the base (output of default runs unchanged)

## Done when

- All checks pass on Linux and Windows CI.
