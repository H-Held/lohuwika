# 033 - Layout tool: current loops (area, length, estimated inductance)

- Status: in-progress
- Difficulty: hard (loop path on real tracks, geometry, optional link to simulation results)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/033-layout-loops
- Merge into: dev
- Needs: LoHuWiKa#032: crate `lohuwika-layout` with board reader, config, baseline compare
- Related: LoHuWiKa#034, LoHuWiKa#042
- Decision: none
- Version impact: Y

## Goal

Human or AI names parts, pads or nets that form a current loop (example: hot
loop of a buck: input cap, high-side FET, low-side FET). Tool gives loop area,
length and estimated inductance. Saved in config, rerun with one command,
compare to baseline: loop got bigger or smaller. Small hot loop = less
ringing and EMI.

## Requirements

- R1: Config `[[loop]]`: `name`, `pads` (ordered list `REF.PAD`, loop closes
  from last to first), optional `max_area_mm2`, optional `current_signal`
  (name of a current in a simulation result). Groups as in LoHuWiKa#032 R3.
- R2: Command `lohuwika layout loops <board> [--config] [--group] [--sim <result.csv>]`.
  Per loop two values:
  - `placement`: polygon through the pad centres in the given order. Area
    (shoelace, mm²), perimeter (mm). Works before routing.
  - `routed`: path along real tracks, arcs and vias of the board between
    consecutive pads (shortest path on copper of the net, Dijkstra on track
    graph). Two consecutive pads of the same footprint on different nets
    (current passes through the part: capacitor, FET, IC) are joined by a
    straight segment between the pad centres: no copper needed, no finding,
    no via (assumed). Zone (pour) of the net counts as a direct straight
    connection on its layer (assumed). Area of the 2D projection, length, via
    count. If any other pair is not connected on copper: `routed` is `null`
    plus finding `pads <a> and <b> not connected on copper`.
- R3: Estimated inductance per loop: equivalent circle with same area,
  `L = µ0 · R · (ln(8R/a) − 2)`, `R = sqrt(A/π)`, `a` = half the narrowest
  track width in the loop (placement: config `default_width_mm`, default
  0.25 mm). Unit nH, 2 decimals. Marked `estimate` in JSON.
- R4: `max_area_mm2` set and exceeded: finding `loop '<name>' area <a> mm² exceeds <max> mm²`.
- R5: `--sim`: CSV from `lohuwika` with time column and the named current.
  Tool adds `max_di_dt` (A/ns) and `score = L · max_di_dt` (V, estimated
  induced voltage peak). Missing signal: error E0711.
- R6: Compare (LoHuWiKa#032 R6): smaller area, length, L, score = `better`.
- R7: AI use: `--json`; also command `lohuwika layout loops --suggest <board> --nets <n1,n2,...>`
  lists pads of the given nets per footprint, so an AI can build `pads`
  without reading the board itself.

## Edge cases and errors

- Loop with fewer than 3 pads: `error E0710: loop '<name>' needs at least 3 pads`, exit 1.
- `--sim` signal missing: `error E0711: signal '<s>' not in '<file>'`, exit 1.
- Pads on both board sides: area is the 2D projection; warning `loop '<name>' uses both sides; area is the projection`.
- Self-crossing pad order (figure eight): area by shoelace is wrong; warning `loop '<name>' crosses itself; check pad order`, area = sum of absolute part areas (assumed).

## Affected areas

- `crates/lohuwika-layout/` (module `loops`), `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Field solver, exact partial inductance, return current in planes below
  traces (later ticket if needed). Changing the board.

## Decisions and assumptions

- 2026-12-08: Henry: loops for chosen parts or nets, in groups, saved in config, rerun and compare.
- (assumed) Circle formula as estimate. Good for trend (bigger or smaller), not for absolute value. Docs say so.
- 2026-12-21: a real loop changes the net inside a part, so no copper joins those two pads; without the straight through-part segment `routed` is always `null`. Same-net pairs still need copper. C2: one removed edge leaves the other three as a path, so both tracks of one pad are removed.
