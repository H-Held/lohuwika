# 108 - Autorouter: differential pairs, length matching, priorities - Eval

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
| C9 | R3 | negative | net order changed in config | nets routed in the new order (log), fixed tracks still unchanged |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
