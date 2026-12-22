# 169 - Transient: Newton fails at t=0 with a current source on a diode string

- Status: in-progress
- Difficulty: medium (one small netlist reproduces it)
- Task: ENG-01
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/169-newton-fail-t0-current-source-diode-string
- Merge into: dev
- Needs: none
- Related: 160, 170, 223 (assumed same Newton damping; diagnose together)
- Decision: none
- Version impact: Z

## Goal

A leakage current pulled through a diode string (LED strip, MOSFET off) must simulate. `lohuwika run` stops at t=0; ngspice runs it.

## Requirements

- R1: `lohuwika run leak_diode_string.cir` finishes with exit code 0 and default settings.

## Edge cases and errors

- A circuit that truly cannot converge keeps the existing error text and exit code 1.

## Affected areas

- `crates/`: Newton iteration and step control in the transient analysis (assumed).

## Out of scope

- Golden data must not change.
- The step limit failure of ticket 160 (`maximum step count ... exceeded`).

## Findings

Measured 2026-12-17 on `a8a37ee` (same code as `d02ca2d`), Windows native build:
`leak_diode_string.cir` -> `Newton iteration failed; decrease max-step or relax tolerances (t=0 s, dt=9.54e-15 s)`.
ngspice 44.2 runs the same file without abort. In the full circuit 1 uA, 10 uA and 50 uA fail, 100 uA runs.

## Decisions and assumptions

- 2026-12-21: C1 checks the value: the six diodes carry < 1e-17 A at 0.17 V each, so R6 drops 10 uA · 100 kOhm = 1 V. The old C2 only produced a parse error.
