# 034 - Layout tool: decoupling capacitors - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`. Fixture `decap.kicad_pcb`
(KiCad 10, own drawing): IC `U1` with VCC pin 7 and GND pin 8; `C1` 1.5 mm from
pin 7 with short tracks; `C2` 12 mm away.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3, R4 | positive | config `C1` to `U1` | `distance_mm` = 1.5000 (fixture value), `routed` loop not `null` and ≤ 10 mm², rating `good`, not marked `placement only` |
| C2 | R4 | negative | config `C2` to `U1` | rating `bad` |
| C3 | R1 | positive | entry without pins | `power_pin` = `U1.7`, `gnd_pin` = `U1.8` in JSON |
| C4 | R2 | positive | `--assign C1:U1,C2:U1 --save-config` | config file has 2 entries; rerun without `--assign` gives same JSON |
| C5 | R2 | negative | `--assign C1-U1` | exit 1, `error E0721: bad --assign value 'C1-U1'; use CAP:IC` |
| C6 | R4 | positive | rules changed in config | output has `rules: custom` and uses the new thresholds |
| C7 | R6 | negative | `C3` on unrelated nets | finding `C3 shares no net with U1`, rating `bad`, exit 0 |
| C8 | E0720 | negative | entry `cap = "U1"` | exit 1, `error E0720: 'U1' is not a two-pad part` |
| C9 | R5 | positive | baseline, move `C2` near `U1`, compare | `trend` `better` for `C2` |
| C10 | R1 | negative | `power_pin = "U1.99"` | exit 1, `error E0703: unknown pad 'U1.99'` |
| C11 | R3 | negative | fixture copy without the track from `C1` to `U1.7` | `routed` = `null` for `C1`, rating marked `placement only` |
| C12 | R5 | negative | baseline, compare the unchanged board | no entry `better`, all `same` |
| C13 | R6 | positive | config `C1` to `U1` | no `shares no net` finding |

## Required tests

- all tests of `lohuwika-layout`.

## Done when

- All checks pass on Windows and Linux. Error E0721 is in `docs/api/layout.md`.
