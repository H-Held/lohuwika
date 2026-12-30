# 290 - Stray field: reach the toroid ratios of the notes

- Status: in-progress
- Difficulty: hard
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/290-stray-field-toroid-ratios
- Merge into: dev
- Needs: none (110 done)
- Related: 110, 109
- Decision: [closed: A](../../decisions/closed/2026-12-23-290-toroid-ratios.md)
- Version impact: Y

## Goal

`lohuwika layout stray` (110) does not reach two ratios of the notes. They are checks C1 and C21 of 110, moved here
unchanged:

| Ratio | Notes | Allowed | Model of 110 |
|---|---|---|---|
| Drum unshielded to toroid | 80 | 40 to 160 | 27.7 (return on top), 5.3 (library toroid, return outside) |
| Toroid, return outside to return on top | more than 10 | above 10 | 5.2 |

With the library values the dipole of the drum is only 4 times that of the toroid. The return wire on top lies half a
body height above the winding, so it cancels only about 80 % at 5 mm.

## Requirements

- R1: The ratio drum to toroid is 80 within a factor of 2, and outside to top is above 10, with the data and geometry that the decision names.
- R2: No constant is set only to reach a ratio. Values come from the geometry or from data with a source.
- R3: `docs/api/layout.md` says no longer that the two ratios are not reached.

## Edge cases and errors

- Parts without the new data work as in 110.

## Affected areas

- `crates/lohuwika-layout/src/stray.rs`, `library/parts/generic_inductor_*.toml`, `library/SPEC.md`, `docs/api/layout.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: split from 110. The targets are not changed.
- 2026-12-30: decision A (Henry): parts, sizes, distance and radius of the return wire are in the decision. Outside to top
  needs the radius of the return wire in the model.
