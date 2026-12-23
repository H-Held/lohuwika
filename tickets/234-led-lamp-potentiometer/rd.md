# 234 - LED, LED strip, incandescent lamp, potentiometer

- Status: in-progress
- Difficulty: hard (four parts, thermal lamp and LED checked against formulas)
- Task: LIB-05
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/234-led-lamp-potentiometer
- Merge into: dev
- Needs: 011 (loads and curves on `dev`), 012 (drives on `dev`)
- Related: 013 (fits these parts), 015
- Decision: none
- Version impact: Y

## Goal

Lighting parts and the potentiometer with probes and drives. No state
machine needed, so independent of relay, button and servo.

## Requirements

Split from 015 on 2026-12-21. Numbers of requirements and checks as in 015.
Common rules R1 to R3 of 015 (generic ids, adjustable parameters, probes) hold here too.

- R13: LED: new parameters `v_f` (2.04 V), `i_f` (20 mA), `tc_vf` (-2 mV/K), `r_th`
  (K/W), `droop` (1/K, 0.005), feature `datasheet_point` (default off): `i_s` is
  computed so that forward voltage is `v_f` at `i_f` (`i_s = i_f / exp((v_f - i_f*r_series) / (n_ideality*Vt))`,
  Vt at 300 K); feature `thermal` (default off): junction temperature
  `ambient_temp + p_el * r_th`, `v_f` shifted by `tc_vf`. Signals `v_f_now`, `i_f_now`,
  `p_el`, `light_rel` (= `i_f_now / i_f * (1 - droop*(temp_junction - 25))`, no
  droop term without `thermal`), `temp_junction`. Defaults: old behaviour, old test passes.
- R14: Strip: drive `dim` (0..1, default 1) scales current. Signals `i_total`,
  `p_total`, `p_led`, `p_rail`, `v_end` (voltage at the far segment), `v_drop_rail`.
- R15: Parameters `v_rated` (12 V), `p_rated` (21 W), `cold_ratio` (R_hot/R_cold at 293 K, default 12, 8 .. 16),
  `c_th` (J/K, 0.05), `t_ambient` (293 K via drive `ambient_temp`, degC). Tungsten law
  `R(T) = R_cold * (T / 293)^1.2`; `R_cold` from rated hot resistance and
  `cold_ratio`; radiated loss `p_rated * (T^4 - Ta^4) / (T_r^4 - Ta^4)`, `T_r =
  293 * cold_ratio^(1/1.2)`.
- R16: Signals `temp_filament` (K), `resistance`, `current`, `power`, `p_rad`.
- R18: Drive `position` (0..1, default 0.5; 0 = wiper at `a`). Parameters `r_total`
  (10 kOhm), `r_end` (end resistance, 5 Ohm), `r_wiper` (series in wiper, 100 Ohm),
  `taper` (enum `linear`, `log_audio`, `log_reverse`), `p_rated` (W, 0.25).
  Fraction `f`: linear `x`; `log_audio` `(10^(2x) - 1) / 99`; `log_reverse`
  `1 - f_audio(1 - x)`. `R_aw = r_total*f + r_end`, `R_wb = r_total*(1-f) + r_end`.
- R19: Signals `r_aw`, `r_wb`, `i_wiper`, `v_wiper` (to `b`), `p_total`, `overpower`
  (1 while `p_total > p_rated`).

## Edge cases and errors

- Potentiometer `position` 1.5: clamped to 1, `W0260`. No new codes.

## Affected areas

- `library/parts/generic_led.toml` (kind `primitive` to `subcircuit`), strip, `library/parts/controls/` (new parts), `library/docs/CATALOG_PLAN.md`, `CHANGELOG.md`, `docs/TASKS.md` row LIB-05.

## Out of scope

- RGB LED protocols (exist), optics beyond relative light output.

## Decisions and assumptions

- 2026-12-21: split from 015 (Henry: his AI decides which tickets to split).
- 2026-12-03: LED becomes `subcircuit` so it can have signals (primitive parts cannot) (assumed; old pins and test unchanged).
- 2026-12-03: audio taper law `(10^(2x)-1)/99` is a common textbook form, chosen here (assumed).
- 2026-12-21: C42: 24 V on 10 kOhm is only 58 mW; 60 V gives 0.36 W > `p_rated` 0.25 W.
