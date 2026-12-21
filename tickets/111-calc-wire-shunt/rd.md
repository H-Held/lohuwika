# 111 - More calculators: wire cross-section, shunt, inductor ripple, decoupling

- Status: blocked
- Difficulty: medium (formulas with sources, follows the pattern of 069)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/111-calc-wire-shunt
- Merge into: dev
- Needs: 069 (`lohuwika calc` framework and value parser on `dev`)
- Related: 068 (IPC-2221 trace width), 098 (shunt with power monitor)
- Decision: none
- Version impact: Y

## Goal

Henry wants quick calculators for everyday sizing, especially wire
thickness, next to the trace width calculator of 069.

## Requirements

- R1: `lohuwika calc wire --current <A> --length <m> [--max-drop <V|%>] [--voltage <V>] [--material cu|al] [--temp <°C>] [--round-trip]`:
  smallest standard cross-section (IEC 60228 series 0.14 to 240 mm²) that
  meets the drop, and the thinnest AWG size that itself meets the drop
  (not a rounding of the mm² value); prints drop, power loss and
  conductor temperature coefficient used. `--round-trip` doubles the length.
- R2: `lohuwika calc awg --awg <n>` and `--mm2 <a>`: conversion both ways,
  diameter and resistance per metre at 20 °C.
- R3: `lohuwika calc shunt --current <A> --range <V> [--power-margin <x>]`:
  shunt resistance for the full-scale voltage, power at full current, next
  E-series value, and the needed power rating with margin (default 2).
- R4: `lohuwika calc ripple --vin <V> --vout <V> --f <Hz> --l <H>` (buck):
  ripple current peak-to-peak; `--ripple <A>` instead of `--l` gives L.
- R5: `lohuwika calc decap --i-step <A> --dv <V> --t <s>`: needed capacitance
  C = I·t/ΔV, and `--f-max <Hz> --esl <H>` gives the self-resonance check.
- R6: `--json` for all; formulas and sources in `docs/api/calc.md`.

## Edge cases and errors

- Values ≤ 0: exit 2, `error E1080: --<name> must be > 0` (code of 069).
- `calc wire` with no cross-section up to 240 mm² meeting the drop: exit 1, `error E1390: no standard cross-section up to 240 mm² meets the drop of <v>`.
- `--max-drop` in % without `--voltage`: exit 2, `error E1391: --max-drop in % needs --voltage`.
- `calc ripple` with `--vout` ≥ `--vin`: exit 2, `error E1392: buck needs --vout below --vin`.

## Affected areas

- `crates/lohuwika-cli` calc module; `docs/api/calc.md`; `CHANGELOG.md`.

## Out of scope

- Changes to the 069 calculators.

## Decisions and assumptions

- 2026-12-11: Copper resistivity 0.017241 Ω·mm²/m at 20 °C, α 0.00393 /K; aluminium 0.02826, α 0.00403 /K (standard values).
- 2026-12-11: E1390 to E1399 reserved (assumed).
- 2026-12-21: AWG 10 (5.26 mm²) is smaller than 6 mm²; the AWG size is picked by the drop limit itself: 10 A · 0.017241 · 10 m / 5.26 mm² = 0.328 V.
