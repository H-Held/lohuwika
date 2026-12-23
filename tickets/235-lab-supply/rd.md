# 235 - Lab supply with current limit

- Status: in-progress
- Difficulty: medium (one part, CV and CC crossover, slew rate)
- Task: LIB-06
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/235-lab-supply
- Merge into: dev
- Needs: 011 (loads on `dev`), 012 (drives on `dev`)
- Related: 016, 017 (uses it)
- Decision: none
- Version impact: Y

## Goal

Adjustable lab supply: voltage, current limit, enable, optional sinking.

## Requirements

Split from 016 on 2026-12-21. Numbers of requirements and checks as in 016.
Common rules R1 to R3 of 016 (generic ids, synthetic data, adjustable parameters, sign of current and power) hold here too.

- R4: Drives `v_set` (V, default 12, 0..60), `i_limit` (A, default 1, 0..10), `enable`
  (0/1, default 1). Parameters `r_out` (5 mOhm), `c_out` (10 uF), `slew_rate` (V/ms, 10), `sink_current`
  (A, 0, 0..10; maximum current the supply can absorb), `cc_knee` (fraction, 0.01: width of the soft current limit).
- R5: Constant voltage `v_set` behind `r_out` while `i_out < i_limit`, constant
  current `i_limit` otherwise (crossover at `R_load = v_set / i_limit`). Output
  voltage follows `v_set` with `slew_rate`. `enable` 0: output open (1 GOhm).
- R6: Unidirectional: absorbs at most `sink_current` (default 0: no sinking).
- R7: Signals `mode` (0 off, 1 CV, 2 CC), `v_out`, `i_out`, `p_out`, `v_set_eff`, `i_limit_eff`.

## Edge cases and errors

- `v_set` negative: clamped to 0, `W0260`. No new codes.

## Affected areas

- `library/parts/sources/generic_power_supply_lab.toml` (new), `CHANGELOG.md`, `docs/TASKS.md` row LIB-06.

## Out of scope

- Real regulator dynamics, remote sense.

## Decisions and assumptions

- 2026-12-21: split from 016 (Henry: his AI decides which tickets to split).
- 2026-12-21: C6, C31 (and the sweeps of C35, C37, C55) run without `.dc` (LoHuWiKa#064): separate runs or a PWL ramp in `.tran`.
