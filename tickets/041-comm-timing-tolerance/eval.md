# 041 - Timing tolerance per protocol - Eval

## Setup

`cargo build --release --locked --workspace`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R2 | positive | `lohuwika comm check --protocol uart --mode 8N1 --tx-baud 9615 --rx-baud 9600` | mismatch 0.1563 %, limit 4.0 %, `ok`, source named |
| C2 | R2 | negative | same with `--tx-baud 10000` | mismatch 4.1667 %, `violation` |
| C3 | R1 | positive | `lohuwika-libcheck library/comm/tolerances.toml` | every row has `source` or `status = "missing"`; 0 errors |
| C4 | R1 | negative | temporary copy: row without `source` and without `status` | libcheck error names the row |
| C5 | R3 | positive | config override uart 8N1 to 4.4 % with reason, C2 input | `ok`; stderr has `notice: tolerance for uart 8N1 changed by user: 4.0 % -> 4.4 % (reason: ...)` |
| C6 | R3 | negative | override without reason | exit 1, `error E0801: tolerance override for uart 8N1 needs a reason` |
| C7 | R4 | positive | engine API test: 3 violations reported, run without `--strict` | exit 0, summary `communication tolerance violations: 3` with table |
| C8 | R4 | negative | same with `--strict` | exit not 0, `error E0800: 3 communication tolerance violations` |
| C9 | R5 | positive | test run with override | test report lists the override |
| C10 | E0802 | negative | `--protocol rs999` | exit 1, `error E0802: unknown protocol 'rs999' or mode '8N1'; known: ...` |
| C11 | edge | negative | override uart 8N1 to 6 % with reason | `warning: uart 8N1 limit 6.0 % is above the physical limit ...` |
| C12 | R5 | negative | test run with override without reason | run fails with `error E0801: tolerance override for uart 8N1 needs a reason` |
| C13 | R6 | positive | link check and content of `docs/api/comm-tolerance.md` | links valid; formula `\|f_tx − f_rx\| / f_rx`, table and override rules present |
| C14 | R6 | negative | temporary copy with a broken link | link check fails and names it |

## Required tests

- all fast tests; tests of `lohuwika-core` run summary.

## Done when

- All checks pass on Windows and Linux. `docs/api/comm-tolerance.md` written. Unverified rows listed in `SUMMARY.md`.
