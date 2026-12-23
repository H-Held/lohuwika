# 034 - Layout tool: decoupling capacitors (distance and loop to their IC)

- Status: in-progress
- Difficulty: medium (uses loop code of 033; rules and rating)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/034-layout-decoupling
- Merge into: dev
- Needs: LoHuWiKa#033: loop area and routed path in `lohuwika-layout`
- Related: LoHuWiKa#042
- Decision: none
- Version impact: Y

## Goal

Human or AI marks capacitors as decoupling caps of an IC. Tool measures
distance and loop (cap → IC supply pin → IC ground pin → cap) and rates
placement. Far away or large loop = cap barely works at high frequency.

## Requirements

- R1: Config `[[decoupling]]`: `cap` (ref), `ic` (ref), optional `power_pin`,
  `gnd_pin` (`REF.PAD`). Without pins: tool takes the IC pin on the same net
  as each cap pad with the shortest distance.
- R2: CLI shortcut `--assign C5:U3,C6:U3` adds entries for one run without
  config (AI use). `--save-config` writes them into the config file.
- R3: Per entry: `distance_mm` (centre of cap power pad to IC power pin),
  loop via LoHuWiKa#033 (`placement` and `routed`, area, length, vias, L
  estimate; cap and IC pin pairs of one footprint are crossed through the
  part, as #033 R2), `rating` `good`, `ok`, `bad`.
- R4: Rating defaults: `good` distance ≤ 2.0 mm and routed loop ≤ 10 mm²;
  `ok` distance ≤ 5.0 mm and loop ≤ 30 mm²; else `bad` (assumed values,
  config `[decoupling_rules]`). Unrouted: rating from placement values only,
  marked `placement only`.
- R5: Summary: count per rating, worst 5 entries. Compare: smaller distance
  and loop = `better`.
- R6: Cap not on a net of the IC: finding, not an error.

## Edge cases and errors

- Bad `--assign` value: `error E0721: bad --assign value '<v>'; use CAP:IC`, exit 1.
- Cap has not 2 pads: `error E0720: '<ref>' is not a two-pad part`, exit 1.
- IC has no pin on a cap net: finding `<cap> shares no net with <ic>`, entry rated `bad`.
- Several IC pins on the power net: nearest one used; JSON names it.

## Affected areas

- `crates/lohuwika-layout/` (module `decoupling`), `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Impedance over frequency, cap self-resonance, plane capacitance. Moving parts.

## Decisions and assumptions

- 2026-12-08: Henry: AI or human marks decoupling caps; distance and small loop are measured and rated.
- (assumed) Thresholds of R4 are a start. Changing them in config is allowed and shown in output (`rules: custom`).
- 2026-12-21: the loop cap → VCC pin → GND pin → cap has no copper through the IC or the cap; it uses the through-part rule of 033 R2, else every entry is `placement only`.
