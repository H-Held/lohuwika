# 187 - `run --reuse` of a file with `.tran` start: measurements differ without error - Eval

## Setup

Release build of the ticket branch, commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | netlist of Findings, `--format bin -o old.bin`, then `--reuse old.bin` | same `vmax` as a new run, or the documented error with exit 1 |
| C2 | R2 | positive | same without start time (`.tran 10n 40u`) | reuse works, same output as before |

## Required tests

- test for C1 in `crates/lohuwika-cli/tests/cache.rs`; all fast tests

## Done when

- All checks and required tests pass.
