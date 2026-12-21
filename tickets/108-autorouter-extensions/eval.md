# 108 - Autorouter: differential pairs, length matching, priorities, post-processing - Eval

## Setup

`cargo build --release --locked`; `kicad-cli` for DRC; test boards with a USB pair and an 8-bit bus.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | route the USB board | D+/D− coupled, uncoupled length ≤ 2 mm, DRC 0 errors |
| C2 | R1 | negative | board with `USB_P` only | finding `pair_incomplete: USB_P`, net routed |
| C3 | R2 | positive | bus group tolerance 0.5 mm | all lengths within 0.5 mm of the longest |
| C4 | R2 | negative | tolerance 0.01 mm in a tight area | `match_failed: ...`, exit 3 |
| C5 | R3 | positive | `fixed` track present | same coordinates after routing |
| C6 | R4 | positive | `--stitch GND` | vias at configured pitch ±0.1 mm inside the zone, DRC 0 errors |
| C7 | R4 | negative | `--stitch SIG1` (no zone) | exit 2, `error E1365: net 'SIG1' has no zone` |
| C8 | R5 | positive | `--via-pullback` alone on a routed board | no via inside a pad, DRC 0 errors |
| C9 | R3 | negative | net order changed in config | nets routed in the new order (log), fixed tracks still unchanged |
| C10 | R5 | negative | `--via-pullback` on a board without vias | exit 0, `route: nothing to do` |
| C11 | R4 | positive | `--zone-vias` alone, board with zone net `GND` | every SMD pad of `GND` has one via, pad edge to via edge ≥ 0.6 mm, DRC 0 errors |
| C12 | R4 | negative | same run | no via added at THT pads or at pads of nets without a zone |
| C13 | R4 | positive | `--shield SIG1,SIG2` on two parallel tracks with a `GND` zone | `GND` vias between the two tracks, DRC 0 errors |
| C14 | R4 | negative | same run | no via outside the stretch where the two tracks run side by side; both tracks unchanged |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
