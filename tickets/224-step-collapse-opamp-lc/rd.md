# 224 - Bug: step collapse with opamp, 2.5 µH wiring and 50 nF strip capacitance

- Status: ready
- Difficulty: hard (cause between opamp macromodel and LC, ngspice runs fine)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/224-step-collapse-opamp-lc
- Merge into: dev
- Needs: none
- Related: 150 (opamp state limit), 217, 223
- Decision: none
- Version impact: Z

## Goal

Fine path of the LED module (opamp current regulator, 2.5 µH lead, 50 nF strip
capacitance): `maximum step count 4000000 exceeded at t = 7.803400e-5 s` with max
step 2 µs and end time 80 ms (cases `FP_tran50n_0.1mA`, `FP_tran50n_1mA`).
ngspice finishes the same circuit in about 0.9 s. Source: gap list of the
Lichtmodul v1.3 part library (Henry, 2026-12-21), item L16.

## Requirements

- R1: Repro netlists and project parts (`generic_opamp_36v` and the others used)
  in `crates/lohuwika-cli/tests/data/regress_224/`.
- R2: Both cases reach 80 ms, exit 0, ≤ 60 s each (release).
- R3: Regulated LED current at 80 ms matches ngspice (offline CSV) within 1 %.
- R4: Cause written in `SUMMARY.md` (opamp `Cp`/`Bo` path, LC, step control).

## Edge cases and errors

- Real oscillation of the circuit (if ngspice shows it too) is not a bug: then
  R3 compares the oscillation amplitude and frequency within 2 %.

## Affected areas

- `crates/lohuwika-core/src/sim/` (step control) or `library/parts/generic_opamp.toml`, test data

## Out of scope

- Slew-rate (217).

## Decisions and assumptions

- 2026-12-21: repro files (`FP_tran50n_*` netlists, project parts, ngspice values in `ERGEBNIS.md`) in `repro/` of this ticket (Henry). Builder copies them to the test data folder of R1.

- 2026-12-21: time limit 60 s per case (assumed).
