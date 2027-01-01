# 414 - Faults in the hotspots of `field --freq` and in `peec`

- Status: in-progress
- Difficulty: hard (geometry of tracks, return current, rounding in the reduction)
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/414-hotspots-and-peec-faults
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#047, #080, #413
- Decision: none
- Version impact: Z

## Goal

An independent review of 047 and 080 after their merge found faults, each shown with a board. Fix them.

## Requirements

- R1: `peec`: an order above the number of independent currents is E1142, not a worse model.
- R2: Tracks of one net that overlap without a common end point count as one track.
- R3: A pad or via of the own net hides a gap of the plane only as far as its clearance on that layer reaches.
- R4: Parallel tracks with current (a meander) over a full plane give no `return path` entry.
- R5: A track over a plane of its own net gives no `return path` and no `slot crossing` entry.
- R6: A return via exactly 1 mm away counts as within 1 mm.
- R7: Reference copper without a port is judged at every sample: a warning, no `return path` entry there.
- R8: Two names of one copper node are one pin of the model.
- R9: `--fmax` outside a sensible range is a usage error.

## Edge cases and errors

- `error E1142: reduction failed at order <k>: Krylov space exhausted (all new vectors deflated)` for R1.
- Parallel tracks too close for the grid: not checked, documented.

## Affected areas

- `crates/lohuwika-layout/` (`field/emc.rs`, `peec/prima.rs`, tests, fixtures), `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Gaps exactly at a branch of a track. Nets as ports (question of 080).

## Decisions and assumptions

- 2027-01-01: limits without a number in 047 are assumed, listed in `SUMMARY.md`.
