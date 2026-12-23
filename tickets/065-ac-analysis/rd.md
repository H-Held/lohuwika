# 065 - AC small-signal analysis `.ac`

- Status: in-progress
- Difficulty: expert (linearisation of every device model, complex sparse solver, numerics)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/065-ac
- Merge into: dev
- Needs: 061 (operating point API on `dev`)
- Related: 066, 067 (build on it), 008 (sparse LU), 054 (`.meas ac`)
- Decision: none
- Version impact: Y

## Goal

Frequency response: gain, phase, bandwidth, filter curves. Most asked
analysis after transient.

## Requirements

- R1: `.ac dec|oct|lin <points> <fstart> <fstop>`; sources with `ac <mag> [<phase>]`.
- R2: Linearisation at the operating point of 061 for every device model the
  engine has (R, L, C, sources, controlled sources, diode, BJT, MOSFET,
  behavioural sources by derivative). A model without small-signal form:
  error E1161.
- R3: Complex sparse LU solve per frequency (complex version of the own
  sparse LU, or a separate complex solver).
- R4: CSV: `freq_hz`, then per node `mag_db(<net>)`, `phase_deg(<net>)`;
  `--ac-format ri` gives real and imaginary parts.
- R5: With 054: `.meas ac <name> max|find|when ...` (e.g. −3 dB frequency).

## Edge cases and errors

- No `ac` source: `error E1160: .ac: no source with ac magnitude`, exit 1.
- Model without small-signal form: `error E1161: .ac: element <e> (model <m>) has no small-signal model`, exit 1.
- Singular matrix at a frequency: `error E1162: .ac: singular matrix at <f> Hz`, exit 1, CSV up to last good frequency.
- `--ac-format` other than `db`, `ri`: `error E1163: --ac-format must be db or ri`, exit 2.

## Affected areas

- `crates/lohuwika-core/` (small-signal stamps per model), `crates/lohuwika-math/` (complex solve), directive parsing, CLI, docs, `CHANGELOG.md`.

## Out of scope

- Noise (066), pole-zero (067), S-parameters.

## Decisions and assumptions

- 2026-12-21: codes moved from E1070, E1071, E1072, E1077: E1070 is taken by `--max-ram`, E1071 and E1072 by 195.
- 2026-12-09: Error range E1160–E1169 (assumed).
- 2026-12-21: C9: a capacitor-only node is not singular at f > 0 (jωC != 0) and fails earlier at the OP; singularity is now forced by a test model.
- 2026-12-21: C2/C3 reference values use the engine thermal voltage 0.02585 V.

## Team

- models: small-signal stamps for all device models, expert
- solver: complex sparse solve, frequency loop, output, hard
- Contract: `tickets/065-ac-analysis/contract.md` (stamp interface).
