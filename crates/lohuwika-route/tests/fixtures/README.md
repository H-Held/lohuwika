# lohuwika-route reference boards (LoHuWiKa#107)

No user data. Parts from the KiCad standard libraries, nets and positions
invented. No tracks: the router adds them. Built with KiCad 10.0.8 `pcbnew` by
`python3 make_boards.py [name ...]` in this folder (new UUIDs change the files).

| File | Layers | Content | Checks |
|---|---|---|---|
| `small.kicad_pcb` + `.kicad_pro` | 2 | 40 x 30 mm; SOIC-8, five 0805, 1x4 header (THT); 8 nets; net class `Power` (0.5 mm) for VCC and GND | C1, C3, C6, C11, C12, C14, C15 |
| `small_keepout.kicad_pcb` + `.kicad_pro` | 2 | `small` plus a keepout (tracks and vias not allowed) over R3 pad 1 | C4: OUT unrouted |
| `dense.kicad_pcb` | 2 | 64 x 48 mm; four SOIC-14, two SOIC-16, 24 x 0805, two 1x8 headers; 55 nets (VCC, GND, 53 signal nets between nearby pins, seed 107) | C2, C7, C9, C10, C16 |
| `four.kicad_pcb` | 4 | 50 x 40 mm; three SOIC-14, 12 x 0805, SMD only; GND zone on In1.Cu, VCC zone on In2.Cu (not filled); 30 nets (seed 4107). With `[route.layers]` In1/In2 `blocked` | C2, C5 |
| `wall.kicad_pcb` | 4 | 30 x 20 mm; net X from J1 (5, 10) to J2 (25, 10); keepout wall on F.Cu and B.Cu (tracks not allowed, vias allowed) from x = 14 to 16 | C13 |
| `corner.kicad_pcb` + `.kicad_pro` | 2 | 20 x 20 mm; net X from J1 (5, 5) to J2 (15, 15), 0.15 mm track (`min_track_width` 0.15); keepout (tracks and vias not allowed) whose corner is 0.074 mm from the straight track, opposite the middle of a diagonal grid step | LoHuWiKa#125: no violation, X routed |
| `post.kicad_pcb` | 2 | 40 x 30 mm (LoHuWiKa#240); GND zone on F.Cu and B.Cu over the board (not filled); C1 to C4 (two SMD pads 1.0 x 1.2 mm each) with 5 GND pads; J1 (THT, 1x3) with VCC and GND; nets without zone VCC, N2, N3, SIG1, SIG2; SIG1 straight at y = 14, SIG2 at y = 17.5 from x = 16.5 to 23.5 and 45° away at both ends; tracks by hand | post C6, C7, C11 to C14 |
| `pullback.kicad_pcb` | 2 | 40 x 30 mm (LoHuWiKa#240), routed by hand, no zone; via in the middle of TP1 (net A), via half on TP3 (net B), both to B.Cu and back to F.Cu by a second via outside pads | post C8 |
| `usb.kicad_pcb` + `.kicad_pro` | 2 | 40 x 20 mm (LoHuWiKa#108); USB_P, USB_N, VBUS, GND from pads 0.5 mm apart to pads 0.65 mm apart; a GND pad in the way; net class `USB` with gap 0.15 mm | 108 C1 |
| `usb_alone.kicad_pcb` + `.kicad_pro` | 2 | `usb` without the net USB_N | 108 C2 |
| `usb_wall.kicad_pcb` + `.kicad_pro` | 2 | `usb` with a keepout for tracks on F.Cu from x = 26 to 28, vias allowed: the pair has to change the layer | 108 |
| `bus.kicad_pcb` | 2 | 50 x 31 mm (LoHuWiKa#108); D0 to D7, 3 mm apart, 40 mm to 29.5 mm long | 108 C3 |
| `bus_tight.kicad_pcb` | 2 | the same, 0.6 mm apart: no room for serpentines | 108 C4 |

Boards of LoHuWiKa#108 built with KiCad 10.0.8. Boards of LoHuWiKa#240 built with KiCad 10.0.9 `pcbnew` (pads drawn in the script, no
library footprints).

KiCad's DRC (`kicad-cli pcb drc`, 10.0.8) on the unrouted boards: no errors,
only unconnected items (and silkscreen warnings on `dense`).
