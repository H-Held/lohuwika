# 037 - PCB thermal: heat spread and electro-thermal coupling over time

- Status: in-progress
- Difficulty: expert (transient heat solver, coupling with 036, validation against analytic cases)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/037-pcb-thermal
- Merge into: dev
- Needs: LoHuWiKa#036 (done): DC current solver with loss output and temperature hook
- Related: LoHuWiKa#039, LoHuWiKa#046 (viewer), OPEN_QUESTIONS "Thermal coupling between parts"
- Decision: none
- Version impact: Y

## Goal

Temperature of the board over time from copper losses and part losses.
Copper gets hotter → resistance rises → current moves. Shows hot spots and
how heat spreads.

## Requirements

- R1: 2.5D model: one temperature node per cell and copper layer, same grid
  as 036. Conduction in copper (k = 390 W/(m·K)), in FR4 in plane
  (0.8 W/(m·K)) and through the board (0.3 W/(m·K)), between layers through
  FR4 and vias. Values in config, these are defaults (assumed, typical FR4).
- R2: Convection and radiation to ambient on both sides: `h` default
  10 W/(m²·K), ambient default 25 °C, emissivity default 0.9. Fixed
  temperature areas (heat sink, screw) in config.
- R3: Heat sources: Joule loss per cell from 036, plus `[[heat_source]]` per
  part (W, footprint area). Hook for parts with own loss (fuses of 038).
- R4: Coupled loop per time step: 036 with σ(T) → losses → temperature →
  repeat until max |ΔT| < 0.01 K (max 50 iterations). Time stepping implicit
  (backward Euler), `dt` config, default 0.1 s.
- R5: Command `lohuwika layout thermal <board> --config <file> --t-end <s> [--steady]`.
  Output: max temperature and position per saved time, temperature per pad
  and part over time (CSV), field snapshots (`--png-every <s>`), energy
  balance per step.
- R6: Accuracy: thin fin (strip, heated at one end, convection) matches the
  analytic fin solution within 2 %. Energy balance: |in − stored − out| <
  10⁻⁶ of input per step.
- R7: Deterministic: same input gives identical CSV.

- R8: If LoHuWiKa#046 is on `dev`: temperature as extra overlay in the same
  viewer (`--view`), time slider over saved steps, click shows T per point
  and part.

## Edge cases and errors

- Not converged in 50 coupling iterations: `error E0910: electro-thermal coupling did not converge at t = <s> s`, exit 1, CSV up to last good step stays.
- Temperature over 1000 °C anywhere: stop, `error E0911: temperature <T> °C at (<x>, <y>) mm; model not valid`, exit 1.
- `dt` ≤ 0: `error E0912: dt must be > 0`, exit 1.

## Affected areas

- `crates/lohuwika-layout/` (module `thermal`), `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Air flow simulation (CFD). Board bending (LoHuWiKa#040). Part models (038).

## Decisions and assumptions

- 2026-12-08: Henry: temperature rise and spread in the board must be visible.
- (assumed) Copper tempco 0.00393 1/K. Both effects needed: hotter copper evens currents, hotter fuses blow earlier (038).
- 2026-12-21: C1 has no analytic solution with radiation (non-linear) and FR4 in-plane conduction, so the fin config switches both off. Estimate for the fin: h_eff ≈ 19.5 W/(m²·K), m ≈ 27 1/m, rise at the source ≈ 140 K (computed, not run). Defaults unchanged.
