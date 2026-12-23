# 110 - Layout check: stray field of inductors into nearby traces

- Status: in-progress
- Difficulty: expert (magnetic dipole and gap fringing estimates, ground-plane shielding, validation against reference values)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/110-layout-inductor-stray-field
- Merge into: dev
- Needs: 109 (stray-field fields `stray_dipole`, `gap_position`, `gap_width_mm`, `winding_return` on `dev`, done); 085 (Kelvin sense nets, R1 victims)
- Related: 033 (loops), 047/049 (near field, PEEC)
- Decision: none
- Version impact: Y

## Goal

Henry's notes show that the inductor type and its placement decide how much
noise couples into nearby traces (toroid about 80 times less than an
unshielded drum core; gap at the outer leg 24 times louder than at the
centre leg; a solid ground plane below a PCB spiral lowers coupling by 93 %).
LoHuWiKa shall rate this on the board and name the bad spots.

## Requirements

- R1: `lohuwika layout stray <board> [--config] [--victims <nets>] [--json]`.
  Victims default: nets marked sensitive in config (`[[sensitive]] net`) plus
  all Kelvin sense nets of 085.
- R2: For each inductor with `construction` data (109): estimated induced
  voltage per victim segment for the inductor's ripple current (from config
  `ripple_a`, `f_hz`, or from a simulation result), using a dipole model
  for the core types and a fringing model at the gap.
- R3: Rules as findings: `gap_too_close` when a conductor is closer than 2 to
  3 gap widths to an air gap (default 3, config); `outer_gap` when
  `gap_position = outer_leg` and a victim is within 10 mm (assumed);
  `toroid_return_outside` when `winding_return = outside`;
  `spiral_no_ground` when a PCB spiral has no solid plane below or a cut-out
  in the plane under it.
- R4: Ranking: list of victims by induced voltage, worst 10, with positions.
- R5: Validation tests reproduce the ratios of the notes within a factor of
  2: drum unshielded vs toroid ≈ 80; outer vs centre gap ≈ 24; spiral with vs
  without plane ≈ 93 % reduction; toroid return top vs outside: top lower by
  more than 10×, outside about 2× the baseline.
- R6: Compare mode: smaller worst induced voltage = `better`.

## Edge cases and errors

- Inductor without `construction`: finding `no_construction_data: <ref>`, skipped.
- No victims: exit 0, line `stray: no victim nets configured`.
- Unknown victim net: exit 1, `error E1380: net '<n>' not on the board`.

## Affected areas

- `crates/lohuwika-layout` new module `stray`; `docs/api/layout.md`; `CHANGELOG.md`.

## Out of scope

- Full field solver (047/049). Changes to 109 data.

## Decisions and assumptions

- 2026-12-11: Ratios from the video notes (source in 109) are plausibility targets within factor 2, not exact values.
- 2026-12-11: E1380 to E1389 reserved (assumed).
- 2026-12-21: added checks for `outer_gap`, `toroid_return_outside` and the top/outside ratio of R5. The "about 2× the baseline" value of R5 has no defined baseline and no check.
- 2026-12-23: C1 and C21 (two ratios of R5) moved to 290. The model does not reach them; the limits are unchanged and wait for a decision.
