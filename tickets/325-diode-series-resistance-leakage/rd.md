# 325 - Bug: silent wrong voltage behind diodes with a small `rs`; fixed steps stop there

- Status: in-progress
- Difficulty: expert
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/325-diode-series-resistance-leakage
- Merge into: dev
- Needs: none
- Related: 281, 322
- Decision: none
- Version impact: Z

## Goal

(B3) `V1 a 0 sin(0 325 50)`, two diodes in series (`is=1e-12`), 1 GOhm to ground, `.tran 100u 40m`, minimum of `v(b)`: -162.58 V with
`rs=0`, -163.44 V with `rs=10m`, -150.46 V with `rs=1m`. Exit code 0, no message. Expected about -162.6 V for all. (B7) The same
netlist with `--fixed-step` stops with `Newton iteration failed` for `rs=10m` and `rs=1`, but runs with `rs=0` and `rs=100`. Full netlists and outputs: `docs/reviews/2026-12-23-322-cleanup.md`.

## Requirements

- R1: The voltage does not depend on a small `rs`: all values from 0 to 100 Ohm within the tolerance of the run.
- R2: Fixed steps run for the same values, or stop with a message that names the cause.
- R3: Results that were right do not change beyond the tolerances of the golden data and oracles.

## Edge cases and errors

- With `cjo` the values agree already: they must stay.
- Two solvers: compiled and general.
- The new unknowns of 281 seem to be used only after Newton has failed: to be proven.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/transient.rs`, `basis.rs`, compiled solver.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: 
