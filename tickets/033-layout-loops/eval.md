# 033 - Layout tool: current loops - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`. Fixtures (KiCad 10, own
drawing, no user data): `loop_square.kicad_pcb` (4 one-pad footprints, same net, at corners of a
10 mm × 10 mm square, tracks 0.5 mm wide along the edges), `buck_good.kicad_pcb`
and `buck_bad.kicad_pcb` (same circuit, hot loop small or large; input cap and
both FETs have loop pads on different nets).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | `loops loop_square.kicad_pcb`, pads in corner order | `placement.area_mm2` = 100.0000, perimeter 40.0000; `routed` area 100.0000, length 40.0000, vias 0 |
| C2 | R2 | negative | fixture copy with both edge tracks at one corner pad removed | `routed` = `null`, finding `pads <a> and <b> not connected on copper` |
| C3 | R3 | positive | C1 | `L_nH` equals hand calculation in test (R = 5.6419 mm, a = 0.25 mm) within 0.01 nH |
| C4 | R3 | negative | temporary copy: use full width instead of half | C3 test fails |
| C5 | R4 | positive | `max_area_mm2 = 150` | no finding |
| C6 | R4 | negative | `max_area_mm2 = 50` | finding `loop 'sq' area 100.0000 mm² exceeds 50 mm²` |
| C7 | R6 | positive | baseline on `buck_bad`, compare with `buck_good` (same refs) | `routed` not `null` on both boards; `trend` = `better` for area, length, L |
| C8 | R6 | negative | baseline on `buck_good`, compare with `buck_bad` | `trend` = `worse` |
| C9 | R5 | positive | `--sim` with CSV, current ramp 1 A in 10 ns | `max_di_dt` = 0.1 A/ns, `score` = L · 0.1 |
| C10 | R5 | negative | `--sim` with CSV without the signal | exit 1, `error E0711: signal 'I(Q1)' not in '<file>'` |
| C11 | R7 | positive | `--suggest --nets VIN,SW,GND` on `buck_good` | lists all pads of these nets per footprint, sorted |
| C12 | R1, E0710 | negative | loop with 2 pads | exit 1, `error E0710: loop 'x' needs at least 3 pads` |
| C13 | R2 | positive | `buck_good`, hot loop pads | `routed` not `null`, no `not connected` finding; `routed` area and length equal the hand values from fixture coordinates (pairs inside one footprint as straight segments) within 0.01 |
| C14 | R7 | negative | `--suggest --nets NOPE` on `buck_good` | exit 1, `error E0703: unknown net 'NOPE'` |

## Required tests

- all tests of `lohuwika-layout`.

## Done when

- All checks pass on Windows and Linux. `docs/api/layout.md` explains that L is an estimate for trends.
