# 178 - PCB copper as a coil - Eval

## Setup

`cargo build --release --locked`. Self-made KiCad 10 fixture boards, 35 um
copper, 20 degC:

- `straight_track`: track 100 mm x 1 mm, coil ends are areas at both track ends
- `straight_zone`: same copper as a filled zone, no track
- `spiral`: square spiral, 14 turns, 9.5 mm to 30 mm, 0.4 mm track (values of
  `generic_inductor_pcb_spiral`), return to the outside by via on `B.Cu`

Reference for the straight conductor (l = 100 mm, w = 1 mm, t = 35 um):
`L = 2e-7 l (ln(2l / (w + t)) + 0.5 + 0.2235 (w + t) / l)` = 115.3 nH,
`R = l / (5.96e7 w t)` = 47.94 mOhm. Both scale with the length left free
between the end areas; the test uses that length.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R2, R3, R7 | positive | `layout coil straight_track --json` | L within 2 %, R within 1 % of the reference |
| C2 | R1, R3 | positive | `straight_zone`, no `use` in the config | same as C1 (zones count by default) |
| C3 | R1 | negative | `straight_zone` with `use = ["tracks"]` | exit 1, `error E1480: coil '<name>': no copper path from <from> to <to>` |
| C4 | R7 | positive | `spiral` | L within 10 % of `modified_wheeler("square", 14, 9.5 mm, 30 mm)` (about 4.69 uH) |
| C5 | R3 | negative | two parallel tracks in series, current back and forth, 1 mm apart | L smaller than the sum of both single tracks (mutual part has the right sign) |
| C6 | R2 | positive | two-layer coil with via | `vias` 1, R contains the via, equal to `layout dc` within 1 % |
| C7 | R4 | positive | `.tran`: 1 V step, 10 Ohm, `L1 a 0 coil=...` on `straight_track` | final current `1 / (10 + R)` and time constant `L / (10 + R)` within 2 % |
| C8 | R4 | negative | `coil=x` without `.board` | exit 1, `error E1482: L1: coil=x needs a .board line`, line number |
| C9 | R4 | negative | `coil=nope` | exit 1, `error E1483: L1: no coil 'nope' in <config>` |
| C10 | R4 | negative | `.board` with a missing file | exit 1, E0700, no output file |
| C11 | R5 | positive | `L1 a 0 4.7u coil=...` | 4.7 uH used, notice of R5 once |
| C12 | R5 | negative | `L1 a 0 coil=...` without value | calculated value used, no notice |
| C13 | R6 | positive | `--netlist coil.lib`, then run with `.include` | same waveform as C7 within 1e-6 relative |
| C14 | R1 | negative | ends on two nets | exit 1, E1481 with both net names |
| C15 | R8 | positive | same call twice | byte-identical JSON |
| C16 | R8 | negative | very small `grid_mm` on a large zone | exit 1, E1484 (or E0901 from the grid), within 10 s, no large memory use |
| C17 | - | positive | ground zone on `B.Cu` under `spiral` | overlap warning names net and layer |
| C18 | - | negative | `spiral` without foreign copper | no overlap warning |
| C19 | R2 | positive | `--save-baseline`, wider spiral, `--compare` | changed values listed with trend |
| C20 | R4 | positive | netlists without `.board`, golden tests | unchanged |
| C21 | R9 | positive | `docs/api/layout.md` | section `coil` with model limits; commands run in the docs test |

## Required tests

- `all`

## Done when

- All checks and required tests pass.
