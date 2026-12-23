# 066 - Noise analysis `.noise`

- Status: in-progress
- Difficulty: expert (noise models per device, adjoint solve, units)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/066-noise
- Merge into: dev
- Needs: 065 (AC solver on `dev`)
- Related: 060
- Decision: none
- Version impact: Y

## Goal

Output and input-referred noise of amplifiers and filters.

## Requirements

- R1: `.noise v(<out>[,<ref>]) <input source> dec|oct|lin <points> <fstart> <fstop>`.
- R2: Noise sources: resistor thermal (4kTR), diode/BJT shot, MOSFET thermal
  and flicker (model parameters `kf`, `af`).
- R3: CSV: `freq_hz`, `onoise_v_per_rthz`, `inoise_v_per_rthz`, plus one
  column per element contribution with `--noise-detail`.
- R4: Integrated noise over the frequency range on stderr (V rms).

## Edge cases and errors

- Input source is not an independent source: `error E1170: .noise: '<s>' is not an independent source`, exit 1.
- Gain to output is 0 at a frequency: `inoise` value `inf`, notice line, exit 0.
- `fstart` ≤ 0: `error E1171: .noise: fstart must be > 0`, exit 1.

## Affected areas

- `crates/lohuwika-core/` (noise stamps), CLI, docs, `CHANGELOG.md`.

## Out of scope

- Transient noise (011 has noise sources in transient).

## Decisions and assumptions

- 2026-12-21: error range E1170 to E1179. Codes moved from E1073 (taken by `--record none`) and E1075 (197).
- 2026-12-09: Temperature 27 °C default, `.temp` respected (assumed).
- 2026-12-21: C1 needs a current source as input, else the resistor is shorted. With a current input `inoise` is in A/√Hz; column name unchanged (assumed).
- 2026-12-21: C3 checked a current density in a voltage column: onoise = sqrt(2qI)·rd, rd = 0.02585/1e-3 = 25.85 Ohm.
