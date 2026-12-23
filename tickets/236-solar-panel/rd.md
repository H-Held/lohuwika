# 236 - Solar panel: irradiance, temperature, shading

- Status: in-progress
- Difficulty: hard (single-diode model from four data values, bypass diodes)
- Task: LIB-06
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/236-solar-panel
- Merge into: dev
- Needs: 011 (loads on `dev`), 012 (drives on `dev`)
- Related: 013 (fits this part), 016
- Decision: none
- Version impact: Y

## Goal

Solar panel from `voc`, `isc`, `vmp`, `imp`, with irradiance, cell
temperature and partial shading.

## Requirements

Split from 016 on 2026-12-21. Numbers of requirements and checks as in 016.
Common rules R1 to R3 of 016 (generic ids, synthetic data, adjustable parameters, sign of current and power) hold here too.

- R14: Single-diode model. Parameters `voc`, `isc`, `vmp`, `imp` (module STC values), `cells_series`
  (integer), `n_ideality` (1.3), `r_sh` (Ohm, 500), `tc_isc` (1/K, 0.0005), `eg` (eV, 1.12), `area` (m2, 1.6).
  `I0` and `Rs` are computed from the four STC values (closed form, `Rs = (a*ln((Iph - Imp - Vmp/Rsh)/I0 + 1) - Vmp)/Imp`,
  `a = n*cells_series*Vt`; document the formula in the part file). Drives `irradiance` (W/m2, default 1000,
  0..1500) and `cell_temp` (degC, 25, -40..100). `Iph = isc*(irradiance/1000)*(1 + tc_isc*(T-25))`,
  `I0(T) = I0_ref*(T/298.15)^3*exp(eg*q/(n*k)*(1/298.15 - 1/T))`.
- R15: Feature `shading` (default off): three substrings in series, each with a bypass diode, drives
  `shade_1`, `shade_2`, `shade_3` (0..1 irradiance factor, default 1). `cells_series` must be divisible by 3 (E0202 style check via parameter `cells_per_substring`, integer, instead of `cells_series`; document).
- R16: Signals `v_mod`, `i_mod`, `p_mod`, `i_ph`, `i_diode`, `i_shunt`, `p_irr_in` (W = irradiance * area),
  `efficiency` (%), `n_bypass` (number of conducting bypass diodes, 0 without `shading`).

## Edge cases and errors

- `voc <= vmp` or `isc <= imp`: ranges cannot express it; the part checks `vmp < voc`, `imp < isc` with a signal-based check, text in the style of `E0206`, recorded in `PROGRESS.md` (assumed).
- No new codes.

## Affected areas

- `library/parts/sources/generic_solar_panel.toml` (new), `CHANGELOG.md`, `docs/TASKS.md` row LIB-06.

## Out of scope

- MPPT charge controller, inverter.

## Decisions and assumptions

- 2026-12-21: split from 016 (Henry: his AI decides which tickets to split).
- 2026-12-03: solar `Rs` closed form neglects the shunt term at Voc (assumed, error budget in checks).
- 2026-12-21: C6, C31 (and the sweeps of C35, C37, C55) run without `.dc` (LoHuWiKa#064): separate runs or a PWL ramp in `.tran`.
