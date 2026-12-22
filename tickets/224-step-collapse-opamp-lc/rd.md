# 224 - Bug: step collapse with opamp, 2.5 µH wiring and 50 nF strip capacitance

- Status: in-progress
- Difficulty: hard (cause between opamp macromodel and LC, ngspice runs fine)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/224-step-collapse-opamp-lc
- Merge into: dev
- Needs: none
- Related: 150 (opamp state limit), 217, 223, 225 (Gear step growth)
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
- R2: Both cases reach 80 ms, ≤ 60 s each (release), exit 0, or exit 3 with
  `m_vled` as the only failed check (the netlists require >= 14.5 V from 1 us,
  while the sink is off until 2 ms).
- R3: LED current `i(vmess)` at 80 ms within 1 % of the LoHuWiKa operating point
  of `repro/ERGEBNIS.md` section 2: 0.1029 mA and 1.0029 mA. (ngspice ends at
  0.0994 and 0.9994 mA; the difference is in the models, not the solver.)
- R4: Cause written in `SUMMARY.md` (opamp `Cp`/`Bo` path, LC, step control).

## Findings

- 2026-12-21, Windows, build of `dev` from 2026-12-17: both repro netlists stop earlier than
  in the goal: `Newton iteration failed` at t=0 s, dt=2.73e-13 s. Not the step count error.
  Why the repro differs from the first report is open: check first.
- Not the bug of LoHuWiKa#225: with its fix the same error at t=0, also with
  `method=trap` (1 mA case).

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
- 2026-12-21: no ngspice CSV exists. The 0.1 mA case differs between LoHuWiKa (0.1029 mA) and ngspice (0.0994 mA) by 3.5 % already at the operating point, so 1 % against ngspice was impossible; reference is now the LoHuWiKa operating point (assumed to be the same quantity as `i(vmess)`).
- 2026-12-21: `.check m_vled min=14.5` fails by construction of the netlists; exit 3 from it is accepted.
