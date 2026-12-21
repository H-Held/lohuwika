# 085 - Layout tool: Kelvin sense check - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`. Fixtures (KiCad 10, own
drawing, no user data), shunt 2512, 5 mΩ, pads 1.4 mm × 3.4 mm, gap 4.7 mm,
INA in SOT-23-8 6 mm away:

- `kelvin_good.kicad_pcb`: net ties at the inner-edge middles, sense pair 0.25 mm tracks, equal length. Each track runs from its tap straight towards the shunt axis to ±0.25 mm (2.1 mm), then 6.0 mm parallel to the `meas` pad, centre distance 0.5 mm.
- `kelvin_outer.kicad_pcb`: same, tap of pad 2 on the outer edge.
- `kelvin_offset.kicad_pcb`: tap of pad 1 on the inner edge, 1.2 mm from the middle.
- `kelvin_wide.kicad_pcb`: taps good, sense tracks 4 mm apart, length difference 5 mm.
- `kelvin_shared.kicad_pcb`: INA sense pin wired to the current track, no net tie.
- `kelvin_4t.kicad_pcb`: 4-terminal shunt (footprint with 4 pads).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R3, R4 | positive | `kelvin kelvin_good.kicad_pcb` | both taps `offset_pct` ≤ 1.0000, `depth_mm` ≤ 0.5000, no finding, exit 0 |
| C2 | R4 | negative | `kelvin kelvin_outer.kicad_pcb` | finding `kelvin_tap_position` for pad 2 with `depth_mm` > 1.0000 |
| C3 | R4 | negative | `kelvin kelvin_offset.kicad_pcb` | finding `kelvin_tap_position` for pad 1, offset 35.2941 % (1.2 / 3.4) |
| C4 | R5 | positive | C1 | no `kelvin_asymmetric` |
| C5 | R5 | negative | C3 | finding `shunt R1: taps not symmetric (35.2941 % / 0.0000 %)` |
| C6 | R6 | positive | C1 with `meas` | `gap_mm` = 0.7720 ± 0.0500 (mean over the whole path, lead-in included), `diff_mm` ≤ 0.1000, no pair finding |
| C7 | R6 | negative | `kelvin kelvin_wide.kicad_pcb` with `meas` | findings `kelvin_pair_gap` and `kelvin_pair_length` |
| C8 | R6 | negative | C1 without `meas` | warning `shunt R1: no meas pads; sense pair not checked`, `pair` = null |
| C9 | R7 | positive | C1 | no `kelvin_shared_net` |
| C10 | R7 | negative | `kelvin kelvin_shared.kicad_pcb` | finding `shunt R1: sense pad U1.1 is on current net VBUS; tap position unknown, use a net tie or a 4-terminal shunt` |
| C11 | R3 | positive | `kelvin kelvin_4t.kicad_pcb` | taps = sense pads, no `kelvin_tap_position`, pair checked |
| C12 | R8 | positive | `kelvin --suggest kelvin_good.kicad_pcb` | one `[[kelvin]]` block with `shunt = "R1"` and both net tie pads |
| C13 | R8 | negative | `--suggest` on fixture where R1 = 10 Ω | no block for R1 |
| C14 | R9 | positive | `--json` twice | byte-identical output, keys as in R9 |
| C15 | R9 | positive | baseline `kelvin_outer`, compare `kelvin_good` | `trend` = `better` |
| C16 | R9 | negative | baseline `kelvin_good`, compare `kelvin_outer` | `trend` = `worse` |
| C17 | E0740 | negative | `shunt` = 3-pad part | exit 1, `error E0740: kelvin 'k1': shunt Q1 has 3 pads; need 2 or 4` |
| C18 | E0741 | negative | `sense` with 1 pad | exit 1, `error E0741: kelvin 'k1': sense needs exactly 2 pads` |
| C19 | R4 | positive | `kelvin_good` rotated 37° (fixture copy) | same `offset_pct` as C1 within 0.5 % |
| C20 | R2 | negative | `lohuwika layout nosuch x.kicad_pcb` | E0706 tool list contains `kelvin` |
| C21 | R10 | positive | doc test (`tests/doc.rs`) | `docs/layout/kelvin.md` exists, links valid, names E0740, E0741 |
| C22 | R1 | positive | C1 config with `max_gap_mm = 0.5` | finding `kelvin_pair_gap` (limit from config used) |
| C23 | R1 | negative | `shunt = "R99"` | exit 1, `error E0703: unknown ref 'R99'` |
| C24 | R2 | positive | `lohuwika layout kelvin kelvin_good.kicad_pcb --json` | tool accepted, exit 0 |
| C25 | R3 | negative | `kelvin_good` copy without net ties and without sense tracks, `sense` set | finding `shunt R1 pad 1: no sense tap found` |
| C26 | R10 | negative | temporary copy of `kelvin.md` without E0741 | doc test fails |

## Required tests

- all tests of `lohuwika-layout`; `cargo clippy -p lohuwika-layout -- -D warnings`; `cargo fmt --check`.

## Done when

- All checks pass on Windows and Linux. Board files unchanged (SHA-256 before = after). `docs/api/layout.md` lists the tool, codes and JSON.
