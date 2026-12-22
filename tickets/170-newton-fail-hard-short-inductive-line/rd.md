# 170 - Transient: Newton fails on a hard short on an inductive line

- Status: in-progress
- Difficulty: expert (step control and Newton, golden data must stay)
- Task: ENG-01
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/170-newton-fail-hard-short-inductive-line
- Merge into: dev
- Needs: none
- Related: 160, 169, 223 (assumed same Newton damping; diagnose together)
- Decision: none
- Version impact: Z

## Goal

A MOSFET stage with a cable inductance must simulate a short circuit and very short PWM pulses. `lohuwika run` stops; ngspice runs the same files.

## Requirements

- R1: `lohuwika run short_no_trip.cir` finishes with default settings.
- R2: `lohuwika run long_line_1pct.cir` finishes with default settings.

## Edge cases and errors

- A circuit that truly cannot converge keeps the existing error text and exit code 1.

## Affected areas

- `crates/`: Newton iteration and step control in the transient analysis (assumed).

## Out of scope

- Golden data must not change.
- The step limit failure of ticket 160 (`maximum step count ... exceeded`).

## Findings

Measured 2026-12-17 on `a8a37ee` (same code as `d02ca2d`), Windows native build. Both files set `.options reltol=1e-3 abstol=1e-6`.

| Netlist | Adaptive | `--fixed-step` |
|---|---|---|
| `short_no_trip.cir` | `Newton iteration failed` at t=94.0 us, dt=1.19e-15 s | `source-ramp interpolation tolerance not reached` |
| `long_line_1pct.cir` | `Newton iteration failed` at t=107.4 us, dt=7.82e-21 s | `source-ramp interpolation tolerance not reached` |

Reference ngspice 44.2, TMAX 2 ns: `short_no_trip` max v(drain) 73.6 V, max shunt current 233 A;
`long_line_1pct` max v(drain) 26.2 V, max shunt current 0.39 A. ngspice changes spike currents with TMAX, so treat them as approximate.

## Decisions and assumptions

- 2026-12-21: C1 named ngspice TMAX 0.5 ns without values; it now uses the values recorded in "Findings" (TMAX 2 ns, the max step of the netlists). C2 got the recorded values.
