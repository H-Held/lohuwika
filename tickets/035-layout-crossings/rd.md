# 035 - Layout tool: "Mikado" crossings of straight connections

- Status: in-progress
- Difficulty: medium (geometry, minimum spanning tree per net, width rules)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/035-layout-crossings
- Merge into: dev
- Needs: LoHuWiKa#032: crate `lohuwika-layout` with board reader, config, baseline compare
- Related: LoHuWiKa#042
- Decision: none
- Version impact: Y

## Goal

Every needed connection is a straight stick between pads, like Mikado sticks
on the board. Count crossings and near-collisions. Score for placement:
fewer crossings = fewer vias, 0 Ω jumpers or detours. Compare placement
versions. Works before routing.

## Requirements

- R1: Sticks per net: Euclidean minimum spanning tree over the pads of the net
  (like KiCad ratsnest). Net with n pads gives n − 1 sticks. Already routed
  copper is ignored (all pads, assumed; option `--unrouted-only` later).
- R2: Stick width: `default_width_mm` (default 0.25 mm). Per net or net class
  `width_mm`, or `current_a`: width from IPC-2221 external layer,
  `I = 0.048 · ΔT^0.44 · A^0.725` (A in mil², ΔT default 10 K, copper
  35 µm default, config `copper_um`, `delta_t_k`). Larger width of both
  wins if both are set.
- R3: Excluded nets: default all nets with a zone on any copper layer, plus
  config list `exclude_nets` (example `GND`). Output lists excluded nets.
- R4: Output:
  - `crossings`: pairs of sticks of different nets whose centre lines
    intersect (endpoints at the same pad do not count).
  - `collisions`: pairs that do not cross, but distance between centre lines
    < (w1 + w2)/2 + `clearance_mm` (default 0.2 mm).
  - totals, per net counts, `total_length_mm`, list of the 20 worst pairs
    with positions.
- R5: Compare: fewer crossings, collisions, total length = `better`.
- R6: Docs state: crossings of straight sticks are not the number of vias
  needed; good for comparing versions, not as absolute count.

## Edge cases and errors

- Net with 1 pad: no stick, no error.
- Two pads at the same position: stick of length 0, ignored, warning `zero-length stick in net '<net>'`.
- `current_a` ≤ 0: `error E0730: current_a must be > 0 for net '<net>'`, exit 1.
- Collinear overlapping sticks of different nets: counted as 1 crossing (assumed).

## Affected areas

- `crates/lohuwika-layout/` (module `crossings`), `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Autorouting, layer assignment, real via count. Changing the board.

## Decisions and assumptions

- 2026-12-08: Henry: sticks with length from distance, default diameter, thicker for high-current nets; return number of crossings.
- 2026-12-08: MST per net, ground and pour nets excluded by default. Reason: else ground dominates and the count explodes.
