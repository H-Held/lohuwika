# 086 - Kelvin sense error in percent from `layout dc` (shunts, voltage taps, feedback)

- Status: in-progress
- Difficulty: hard (couple `[[kelvin]]` entries to the dc cell field, ideal reference value, synthetic proof boards)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/086-kelvin-error-dc
- Merge into: dev
- Needs: LoHuWiKa#085: `[[kelvin]]` config and tap points on `dev`
- Related: LoHuWiKa#036 (dc solver, done), LoHuWiKa#068 (same dc currents), LoHuWiKa#049 (HF later)
- Decision: none
- Version impact: Y

## Goal

LoHuWiKa#085 says where a tap is wrong. This ticket says how much it costs:
measurement error in percent (shunts) or millivolt (voltage taps, converter
feedback, comparator references), computed from the real DC current
distribution in the copper. Makes the rule "tap at the inner-edge middle"
provable on every board and shows when a GND reference sits in the return
current (example Lichtsteuerung v1.3: over-current comparator measures shunt
voltage against GND, GND plane carries 15 A).

## Requirements

- R1: `lohuwika layout kelvin <board> --dc` runs the dc solver with the
  `[[dc_source]]`, `[[dc_sink]]`, `[[dc_element]]` items of the config
  (LoHuWiKa#036) and reports per `[[kelvin]]` entry with `shunt`:
  `v_sense_mv` = potential difference between the two tap points
  (LoHuWiKa#085 R3, cell under the tap), `v_ideal_mv` = shunt current × shunt
  resistance (`[[dc_element]]` of the shunt), `error_pct` = (v_sense − v_ideal) / v_ideal · 100.
- R2: Finding `kelvin_error` when `|error_pct| > max_error_pct` (config,
  default 1.0): `shunt <ref>: sense error <e> % (<v_sense> mV measured, <v_ideal> mV ideal)`.
- R3: Proof the rule pays off (golden relation, no fixed number): synthetic
  board, 2512 shunt 5 mΩ, 10 A, track 3 mm, taps (a) inner-edge middle,
  (b) 2 mm outside the pad on the current track. Result: `|error_pct(b)|`
  ≥ 5 × `|error_pct(a)|` and `|error_pct(b)|` ≥ 5 %. Values written to
  `docs/layout/kelvin.md` as example table.
- R4: Config `[[sense]]` for voltage taps: `name`, `tap` (pad, for example
  divider top `R71.2`), `ref` (pad where the voltage is meant, for example
  `C3.1`), optional `gnd_tap` and `gnd_ref` (pads), `max_error_mv`
  (default 5.0). Result `error_mv` = (V(tap) − V(ref)) − (V(gnd_tap) − V(gnd_ref)).
  Finding `sense_error`: `sense '<name>': <e> mV between tap and reference (limit <l> mV)`.
- R5: Same `[[sense]]` serves converter feedback (tap = divider top, ref =
  output cap pad, gnd_tap = divider bottom, gnd_ref = IC GND pin) and
  comparator references (tap = threshold divider GND, ref = shunt GND tap).
  Doc gives one example for each.
- R6: JSON: `results` gets `{name, kind: "shunt"|"sense", error_pct | error_mv, v_sense_mv, v_ideal_mv, ok}`,
  worst first, compare with baseline: smaller |error| = `better`.

## Edge cases and errors

- `--dc` without dc items: `error E0742: kelvin --dc needs [[dc_source]] and [[dc_sink]] items in the config`, exit 1.
- Shunt without `[[dc_element]]`: `error E0743: kelvin '<name>': no dc_element for shunt <ref>`, exit 1.
- Shunt current 0 (|v_ideal| < 1 µV): `error_pct` = null, warning `shunt <ref>: no current; error not defined`.
- Tap not found (LoHuWiKa#085 `kelvin_no_tap`): entry skipped in `--dc`, finding stays.
- dc solver errors: existing E0900 to E0904 unchanged.

## Affected areas

- `crates/lohuwika-layout/src/kelvin.rs`, `config.rs` (`[[sense]]`), `dc/` (read potential at a point; no solver change).
- `crates/lohuwika-cli/src/lib.rs` (`--dc` for tool `kelvin`).
- `crates/lohuwika-layout/tests/kelvin_dc.rs`, fixtures.
- `docs/api/layout.md`, `docs/layout/kelvin.md`, `CHANGELOG.md`.

## Out of scope

- AC or HF error (LoHuWiKa#049 later). Thermal EMF, temperature coefficient of the shunt.
- Changing the dc solver or its tolerances.

## Decisions and assumptions

- 2026-12-09: Henry: Kelvin rule "überall einbauen". Error by DC field is the measure for every kind of sense tap.
- (assumed) Limit 1 % for shunts, 5 mV for voltage taps. Reversible by config.
- (assumed) R3 as relation, not the +41 % of the video: geometry of the video is unknown.
