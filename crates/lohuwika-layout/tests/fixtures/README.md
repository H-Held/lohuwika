# lohuwika-layout test boards

No user data. Parts from the KiCad standard libraries, nets and positions
invented.

| File | Made with | Purpose |
|---|---|---|
| `two_layer_small.kicad_pcb` | KiCad 10.0.8 `pcbnew` Python API, `make_fixtures.py` | main board of the eval (C1, C3, C7, C9) |
| `thirty_findings.kicad_pcb` | same | 15 resistors without nets: 30 findings (C12, C13) |
| `kicad6_board.kicad_pcb` | by hand, KiCad 6 header (`version 20211014`) | rejected as not KiCad 10 (C2). KiCad 6 itself was not available |
| `two_layer_small.info.json` | `lohuwika layout info two_layer_small.kicad_pcb --json`, checked against the counts below | golden output for byte stability (C7, C8) |

Rebuild the KiCad 10 boards: `python3 make_fixtures.py` in this folder (needs
KiCad 10 with `pcbnew` and the standard footprints). The script prints the
reference values below from KiCad's own API.

## kelvin_*.kicad_pcb (LoHuWiKa#085)

Written by `python3 make_kelvin.py` as text; not opened in KiCad (not available on that machine).
Shunt R1 (5 mOhm, 2512) with its middle at (30, 20): pads 1.4 x 3.4 mm, 4.7 mm between the inner
edges, so pad centres at x = 26.95 and 33.05. Load tracks from J1 and J2. U1 in SOT-23-8, 6 mm below,
inputs on pins 1 and 2. Net ties NT1, NT2: pad 1 0.2 x 0.3 mm on the shunt pad at the inner edge,
centre 0.1 mm inside. Sense tracks 0.25 mm wide, to 0.25 mm beside the middle, then 6 mm parallel.

| File | Difference |
|---|---|
| `kelvin_good` | - |
| `kelvin_outer` | tap 2 at the outer edge, 1.3 mm inside |
| `kelvin_offset` | tap 1 1.2 mm beside the middle: 1.2 / 3.4 = 35.2941 % |
| `kelvin_wide` | sense tracks 4 mm apart, one 5 mm longer |
| `kelvin_shared` | no net ties; U1.1 on the load track, U1.2 on an own track from the shunt pad |
| `kelvin_4t` | R1 with 4 pads, sense pads 2 and 3 |
| `kelvin_rotated` | `kelvin_good` turned by 37 degrees |
| `kelvin_track` | tap 2 at the lower edge of the current track, 2 mm outside of the pad (LoHuWiKa#086) |

The round ends of the 3 mm load tracks reach 0.8 mm over the inner pad edge and touch the net ties. `dc` warns about
cells of two nets there. No load current flows there.

## divider.kicad_pcb (LoHuWiKa#086)

Written by `make_kelvin.py`, not opened in KiCad. Two tracks 30 x 3 mm between the inner edges of 3 x 3 mm pads:
VOUT from J1 to J2, GND from J3 to J4, 8 mm below. 35 um copper at 20 degrees: 15 mm are
0.015 / (5.96e7 * 0.003 * 35e-6) = 2.397 mOhm. Taps with 0.5 mm tracks that carry no current: R71.2 (VOUT) and
R72.2 (GND) in the middle; R73.2 and C3.1 (VOUT), C3.2 (GND) at J2 and J4. The net FB has no tracks.

## two_layer_small.kicad_pcb: reference counts

Counted once by hand from `make_fixtures.py` and confirmed with KiCad 10.0.8
`pcbnew` on 2026-12-09.

| Item | Count | Detail |
|---|---|---|
| footprints | 4 | U1 SOIC-8 at (20, 15) 90 deg; R1 0603 at (10, 10); R2 0603 at (30, 10) on the back; C1 0603 at (10, 20) 180 deg |
| pads | 14 | 8 + 2 + 2 + 2 |
| pads without net | 5 | U1.1, U1.3, U1.5, U1.6, U1.7 |
| nets | 3 | GND, SIG, VCC |
| tracks | 6 | 5 straight, 1 arc |
| arcs | 1 | VCC, (5, 10) over (3.535534, 13.535534) to (5, 15) |
| vias | 2 | SIG at (25, 10), GND at (12, 22); size 0.6, drill 0.3 |
| zones | 1 | GND on B.Cu, outline (1, 1) to (39, 29): 1064 mm2 |
| copper layers | 2 | F.Cu, B.Cu |
| board size | 40 x 30 mm | Edge.Cuts rectangle (0, 0) to (40, 30), centre line. KiCad's `GetBoardEdgesBoundingBox` gives 40.05 x 30.05 because it adds the 0.05 mm line width |

Track length per net from KiCad (`GetLength`): VCC 15.550816 mm, SIG
12.344327 mm, GND 0 mm.

Pad positions from KiCad (`GetPosition`), mm: R1.1 (9.175, 10), R1.2
(10.825, 10); U1.1 (18.095, 17.475), U1.8 (18.095, 12.525); C1.1 (10.775, 20);
R2.1 (29.175, 10), R2.2 (30.825, 10).

## thirty_findings.kicad_pcb

15 footprints R1 to R15 (0603) at x = 5 + 3k, y = 10; 30 pads, none with a
net; Edge.Cuts rectangle 50 x 20 mm; no tracks, vias, zones.

## line, slot_cross, slot_plain, return_detour, layer_change, layer_change_gnd (LoHuWiKa#047)

Written by `python3 make_emc.py` as text (helpers of `make_peec.py`); not opened in KiCad. Own pads
`own:Pad`, 35 um copper.

| File | Content |
|---|---|
| `line` | track LINE 0.5 mm wide on F.Cu, (5, 9.75) to (25, 9.75); board 30 x 20 mm, 1.6 mm; no other copper |
| `slot_cross` | track SIG 1 mm on F.Cu, (2.5, 7.5) to (21.5, 7.5); GND plane on B.Cu (1, 1) to (23, 13) with a slot x = 11 to 13, y = 3 to 12; pads J1, J2 (SIG, F.Cu) and J3, J4 (GND, B.Cu) at the track ends; board 24 x 14 mm, 0.4 mm |
| `slot_plain` | `slot_cross` without the slot |
| `return_detour` | U-shaped track SIG 1 mm on F.Cu: (2.5, 12.5) up to (2.5, 3.5), to (19.5, 3.5), down to (19.5, 12.5); full GND plane on B.Cu (1, 1) to (21, 15); pads as `slot_cross` at the two ends; board 22 x 16 mm, 0.4 mm |
| `layer_change` | track SIG 0.5 mm from J1 (2.25, 5.25) on F.Cu to a via (10.25, 5.25), size 0.5, drill 0.25, then on B.Cu to J2 (18.25, 5.25); board 20 x 10 mm, 1.6 mm |
| `layer_change_gnd` | `layer_change` plus a GND via (10.25, 5.75), size 0.4, drill 0.2: 0.5 mm from the signal via, centre to centre |
| `plane_1mm6`, `plane_3mm2` | track SIG 1.5 mm on F.Cu, (3.5, 12) to (26.5, 12); full GND plane on B.Cu; pads as `slot_cross` at the ends; board 30 x 24 mm, 1.6 and 3.2 mm |
| `slot_pieces` | `slot_cross` with the track in ten pieces of 1.9 mm |
| `slot_diagonal` | as `slot_cross`, track 1.6 mm wide from (2.5, 3.5) to (21.5, 10.5), pads at its ends, slot open to the lower board edge |
| `return_vias` | `slot_plain` with the GND pads J3, J4 on F.Cu at y = 9.5, each with a GND track to a GND via at y = 11.5 |
| `change_other_via` | `layer_change` plus a GND plane on B.Cu (1, 1) to (9, 9) and a via of net OTHER 0.5 mm from the signal via |
| `change_gnd_pad` | the same with a plated GND pad J5 0.9 mm from the signal via instead |
| `slot_overlap` | slot x = 11 to 13 mm as `slot_cross`, under two tracks that overlap from x = 12 to 12.2 |
| `slot_pad` | slot x = 10 to 14 mm with a pad TP1 of SIG on F.Cu in its middle |
| `pad_clearance` | full GND plane with the clearance of a plated pad TP1 of SIG at (12, 7.5), 2 x 2 mm |
| `meander` | track SIG 0.5 mm with five legs 1.5 mm apart over a full GND plane |
| `hairpin_slot` | track SIG out along y = 6 and back along y = 9 over the slot x = 11 to 13 |
| `ground_strap` | track SIG and a GND track 2 mm beside it, with a GND via to the full plane at each end; 1.6 mm board |
| `via_at_1mm` | as `layer_change_gnd`, signal via at y = 2.2, GND via at y = 1.2 |
| `island` | GND plane with an island of net VCC from x = 10 to 20 under the track |
| `slot_long_overlap` | `slot_overlap` with an overlap from x = 11.4 to 12.6 |
| `slot_twice`, `slot_side` | slot x = 11 to 13 under two tracks of SIG, at the same place and 1 mm beside each other |
| `slot_no_net` | `slot_cross` without net names |
| `wide_clearance` | full GND plane with a hole of 5 x 5 mm around a plated pad TP1 of SIG at (12.5, 7.5) |
| `crossings` | full GND plane, three short tracks of nets X7.5, X11.5, X15.5 on B.Cu cross under the track |
| `own_copper` | track SIG over a pour of SIG, then over GND with a slot x = 26 to 28; board 36 x 16 mm |
| `slot_thin_first` | slot x = 11 to 13 under a track of 0.3 mm and one of 5 mm with the same end points |
| `three_tracks` | three tracks of SIG, 2 mm wide, side by side over a full GND plane |
| `slanted_slot` | GND plane with an open slot of 5 mm at 45 degrees and a plated pad TP1 of SIG in it |

## strip.kicad_pcb, fan_sym.kicad_pcb, fan_asym.kicad_pcb (LoHuWiKa#036)

Built by `python3 make_fixtures.py strip fan_sym fan_asym`. One net each, own
footprints with one rectangular SMD pad on F.Cu, no stackup (35 um copper).

- `strip`: pads J1 (2.5, 5) and J2 (57.5, 5), 5 x 5 mm; track (2.5, 5) to
  (57.5, 5), width 5 mm, F.Cu; Edge.Cuts 60 x 10 mm. Copper between the inner
  pad edges: 50 x 5 mm, so `R = ρ·L/(W·t)` = 1.678e-8 * 0.05 / (0.005 *
  35e-6) = 4.794 mOhm.
- `fan_sym`: square zone 0 to 40 mm on F.Cu, filled by KiCad (solid pad
  connection; fill 0.5 mm inside the edge); input pad J1 at (20, 20), outputs
  J2 (20, 3), J3 (37, 20), J4 (20, 37), J5 (3, 20), all 4 x 4 mm.
- `fan_asym`: same, input pad J1 at (20, 10), near J2.

## plane_slot.kicad_pcb, plane_plain.kicad_pcb, tracks_only.kicad_pcb (LoHuWiKa#046)

Built by `python3 make_fixtures.py plane_slot plane_plain tracks_only`.

- `plane_plain`: zone on F.Cu 0 to 60 x 0 to 30 mm (net G, filled by KiCad,
  solid pad connection), input pad J1 (5, 15), output pad J2 (55, 15), both
  4 x 4 mm; Edge.Cuts 60 x 30 mm.
- `plane_slot`: the same plus a keepout (rule area, no fill) 1 x 24 mm from
  (29.5, 3) to (30.5, 27): 3 mm of copper left above and below the slot.
- `tracks_only`: no zone. Pads J1 (5, 10), J2 (45, 5), J3 (45, 15), 2 x 2
  mm, net GND. F.Cu: (5, 10) to (25, 10) 2 mm wide; (25, 10) to (25, 5) to
  (45, 5) 1 mm. J3 by a detour: (25, 10) to (25, 15) on F.Cu, via at (25,
  15), (25, 15) to (40, 15) on B.Cu, via at (40, 15), (40, 15) to (45, 15)
  on F.Cu; all 1 mm. Vias 0.6 mm, drill 0.3 mm. Edge.Cuts 50 x 20 mm.

## loop_square, buck_good, buck_bad (LoHuWiKa#033)

Written by `python3 make_loops.py` as text; not opened in KiCad (not available on that machine).
All pads are 1 x 1 mm on the front.

| Board | Content |
|---|---|
| `loop_square` | J1 to J4 with one pad each at the corners of a 10 x 10 mm square, net `N`, one 0.5 mm track per edge |
| `buck_good` | C1, Q1, Q2, L1. Hot loop 7 x 4 mm plus 2 x 4 mm at the switch node; tracks 1 mm, ground 0.8 mm |
| `buck_bad` | same parts, C1 10 mm further away; ground over the back, 6 mm below, 2 vias, 0.6 mm wide there |

## decap (LoHuWiKa#034)

Written by `python3 make_decap.py` as text; not opened in KiCad (not available on that machine).
All pads are 1 x 1 mm on the front, all tracks 0.5 mm wide.

- U1: 8 pads. VCC on pins 7 (26, 16) and 1 (20, 14), GND on pins 8 (26, 14) and 4 (20, 20).
- C1: 1.5 mm from pin 7, straight tracks to pins 7 and 8. Loop 1.5 x 2 mm.
- C2: 12 mm from pin 7, tracks on from C1. Loop 12 x 2 mm.
- C3: nets `A` and `B`, which U1 does not have.

## mcu_decap, converter (LoHuWiKa#101)

Written by `python3 make_reference.py` as text; not opened in KiCad (not available on that machine).
Own drawings, not the layout of a manufacturer. All pads are 1 x 1 mm on the front.

- `mcu_decap`: U1 at (25, 20) with VDD on the pins 1, 7, 13, 19 and GND next to each. C1 to C4 (pads
  2 mm apart) sit 2, 3, 1.5 and 4 mm in front of these pins. Tracks 0.5 mm, straight.
- `converter`: U1 at (25, 20), turned by 90 degrees: VIN pin 1 (23, 23), SW pin 2 (23, 17), GND pin 3
  (27, 23). C1 at (25, 27), pads 4 mm apart: input loop 4 x 4 mm, plus 0.5 x 4 mm of a detour of the
  ground track. L1 (23, 12) to (33, 12), C2 (33, 20) to (33, 23). Tracks 1 mm. Output loop
  10 x 11 mm less a triangle of 4 x 6 mm: 98 mm².

## coil (LoHuWiKa#178)

Written by `python3 make_coil.py` as text, each with its config `<board>.toml`; not opened in KiCad (not
available on that machine). Copper 35 µm, thickness 1.6 mm. The script also writes the board of
`examples/pcb-coil`.

| Board | Content |
|---|---|
| `coil_straight_track` | one track 100 x 1 mm; coil `bar` with 99 mm between its two areas |
| `coil_straight_zone` | the same copper as a filled zone, no track |
| `coil_hairpin` | two such tracks, 1 mm of space between them, joined at one end; coil `pair` |
| `coil_two_layer` | 40 mm on the front, a via, 40 mm back on the other side; coil `fold` |
| `coil_spiral` | square spiral, 14 turns, 9.5 to 30 mm, track 0.4 mm, way back over a via on `B.Cu`; coil `ant` |
| `coil_spiral_ground` | the same with a ground zone on `B.Cu` below a part of the turns |

## bar, two_bars, return_paths, peec_overlap, peec_large (LoHuWiKa#049)

Written by `python3 make_peec.py` as text; not opened in KiCad. Zones are filled rectangles, so the
0.5 mm grid of `hf` (origin at the board corner) takes every copper area exactly. 35 um copper, board
1.6 mm thick unless named.

- `bar`: zone BAR on F.Cu, (5, 9.5) to (25, 10.5): 20 x 1 mm, 2 cell rows. Board 30 x 20 mm. With the
  ports in the first and last cell column the copper between their centres is 19.5 x 1 mm.
- `two_bars`: as `bar` twice, nets A (y = 9.5 to 10.5) and B (y = 12.5 to 13.5): 2 mm gap, 3 mm
  between the centre lines.
- `return_paths`: board 30 x 30 mm, 0.4 mm thick. Net SIG. Track (4, 5) to (26, 5), 1 mm, F.Cu, pad J1.1
  (1 x 1 mm, F.Cu) at (4, 5); via (26, 5), 1 mm, drill 0.5 mm, to B.Cu. On B.Cu a ring of 1 mm strips:
  under the track y = 4.5 to 5.5 (path 1), and beside it x = 3.5 to 4.5 and 25.5 to 26.5 down to y = 25.5
  and y = 24.5 to 25.5 (path 2, 20 mm beside the track). Pad J2.1 (1 x 1 mm, B.Cu) at (4, 5) under J1.1.
- `peec_overlap`: `bar` on F.Cu and on B.Cu, board 0.000001 mm thick: two nearly identical layers.
  THT pads J1.1 (4.5, 10) and J2.1 (25.5, 10), 1 x 1 mm, drill 0.5 mm, join them at both ends.
- `peec_large`: zone GND on F.Cu over the whole board, 100 x 100 mm.

## prima_two_port (LoHuWiKa#080)

Written by `python3 make_prima.py` (uses `make_peec.py`); not opened in KiCad. Board 20 x 16 mm,
0.4 mm thick, net SIG. Track (4.5, 5.5) to (15.5, 5.5), 1 mm, F.Cu; via (15.5, 5.5), 1 mm, drill
0.5 mm. On B.Cu a ring of zones (4, 5) to (16, 6), (4, 5) to (7, 13), (13, 5) to (16, 13), (4, 10)
to (16, 13): return path under the track and a wide one beside it. Pads 1 x 1 mm: J1.1 (4.5, 5.5)
F.Cu, J2.1 (4.5, 5.5) B.Cu, J3.1 (10.5, 5.5) F.Cu. With `peec_grid_mm = 1.0` and ports
`J1.1:J2.1,J3.1:J2.1`: 126 segments, 83 node voltages.

## fin (LoHuWiKa#037)

Written by `python3 make_thermal.py` as text; not opened in KiCad (not available on that machine).
Copper strip 100 x 10 mm on the front, 70 um, on a board of the same size, 1.6 mm. R1 (1 x 10 mm) at the left
end is the heater, TP1 the same at the right end. No copper on the back.

## coupled_traces.csv (LoHuWiKa#361)

Written by `python3 make_coupled_traces.py > coupled_traces.csv` (standard library only): capacitance of two parallel traces over a
plane by boundary elements, a method that the program does not use. `--check` compares one trace with Hammerstad and Jensen (0.1 % below) and shows a
coarser mesh (within 0.5 %).
