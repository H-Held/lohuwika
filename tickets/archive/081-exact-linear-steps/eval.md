# 081 - Exact time steps for linear subcircuits - Eval

## Setup

`cargo build --release --locked`. Benchmarks via `scripts/benchmark.sh`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | report file | 5 circuits, times and errors in a table, commands to repeat |
| C2 | R1 | negative | rerun one benchmark command from the report | result within 10 % of report value (else report invalid) |
| C3 | R2 | positive | decision stated with numbers | matches rule (≥ 2 circuits, −30 %) |
| C4 | R2 | negative | phase 2 code present although rule not met | not allowed: `git diff` shows no engine change |
| C5 | R3 | positive | (phase 2) `linexact=1` on LC filter | run time as in report ±10 % |
| C6 | R3 | negative | (phase 2) floating capacitor loop | notice `linexact: ... not eligible: ...`, result as default |
| C7 | R4 | positive | (phase 2) all golden circuits with `linexact=1` | within engine tolerances |
| C8 | R4 | negative | (phase 2) temp change: the matrix exponential returns `I + A·h` (no scaling and squaring); repeat C7 | the comparison of C7 (run with `linexact=1`) fails |

## Required tests

- `all`

## Done when

- Phase 1 report merged; phase 2 only per R2.
