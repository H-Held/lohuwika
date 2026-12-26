# 047 - EMC: high-frequency return current paths and near field in the viewer

- Status: in-progress
- Difficulty: hard (viewer modes on top of 046, near field by Biot-Savart, hotspot rules)
- Task: INT-08
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/047-hf-return-current-emc
- Merge into: dev
- Needs: LoHuWiKa#046: field viewer; LoHuWiKa#049: PEEC current per frequency
- Related: LoHuWiKa#036, LoHuWiKa#033 (loops)
- Decision: none
- Version impact: Y

## Goal

At DC, current takes the path of least resistance. At high frequency the
return current runs under the signal trace (least inductance). Gaps, slots and
layer changes without stitching vias then force big loops: the main EMC risk.
Show this in the viewer of LoHuWiKa#046 per frequency, plus the magnetic near
field above the board, as with a near-field probe.

## Requirements

- R1: `lohuwika layout field <board> --freq <list> --view <out.html>`: frequency
  selector in the viewer. Per frequency: |J| arrows and phase (colour) from
  LoHuWiKa#049. Default list if not given: 1 kHz, 1 MHz, 10 MHz, 100 MHz
  (assumed).
- R2: Side by side or toggle: DC (046) vs chosen frequency, so the change of
  the return path is visible.
- R3: Near-field overlay: |H| in A/m at a height above the board (config,
  default 1 mm), Biot-Savart over the segment currents (closed formula for
  finite straight segments, quasi-static).
- R4: Hotspots per frequency (JSON too): return path interruptions (current
  under a trace leaves the area under it by more than 2 mm, assumed), slot
  crossings, layer changes of a signal without a ground via within 1 mm
  (assumed), near-field maxima with position.
- R5: Same input gives identical HTML and JSON.

## Edge cases and errors

- Frequency list empty: `error E0944: no frequency given`, exit 1.
- Height below the board surface: `error E0943: near-field height must be > 0 mm above the copper`, exit 1.
- Errors of 049 (size guard) pass through; no HTML written.

## Affected areas

- `crates/lohuwika-layout/` (modules `field`, `nearfield`), `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Spectrum from a transient simulation (INT-08 second part, later ticket). Radiated far field, standards limits.

## Decisions and assumptions

- 2026-12-21: E0942 is taken by `field` (cannot write). Empty frequency list gets E0944.
- 2026-12-08: Henry: EMC view together with the vector field. His AI: own ticket after 046 and 049, because HF needs PEEC; the DC picture can mislead for EMC.
- Error range shared with 046 (E0940 to E0949).
- 2026-12-21: added checks for R1, R2, R4, R5. Distances 2 mm and 5 mm in C14, C15 are test margins (assumed).
