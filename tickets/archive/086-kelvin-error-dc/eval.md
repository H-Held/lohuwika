# 086 - Kelvin sense error from `layout dc` - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`. Fixtures (KiCad 10, own
drawing): `kelvin_good.kicad_pcb` and `kelvin_outer.kicad_pcb` from LoHuWiKa#085
plus `kelvin_track.kicad_pcb` (tap 2 mm outside pad 2 on the 3 mm current
track), config with source 10 A on the input pad, sink 0 V on the output pad,
`[[dc_element]]` R1 5 mΩ. `divider.kicad_pcb`: 10 A track 30 mm × 3 mm,
divider top tapped at the track middle, reference pad at the track end.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `kelvin kelvin_good.kicad_pcb --dc` | `v_ideal_mv` = 50.0000, `|error_pct|` < 1.0000, no finding |
| C2 | R2 | negative | `kelvin kelvin_track.kicad_pcb --dc` | finding `kelvin_error` with message format of R2 |
| C3 | R3 | positive | test `kelvin_dc::rule_pays_off` | `|e(track)|` ≥ 5 × `|e(good)|` and ≥ 5 % |
| C4 | R3 | negative | temporary copy: tap point moved to pad centre in code | C3 test fails |
| C5 | R4 | positive | `[[sense]]` tap at track end = ref | `error_mv` < 0.1000, no finding |
| C6 | R4 | negative | `divider.kicad_pcb`, tap at track middle | `error_mv` = drop of 15 mm track at 10 A within 5 % of hand value in test (1 oz, 20 °C); finding `sense_error` |
| C7 | R5 | positive | doc test | `docs/layout/kelvin.md` has feedback and comparator examples, config blocks parse |
| C8 | R6 | positive | `--json` twice | byte-identical |
| C9 | R6 | negative | baseline `kelvin_good`, compare `kelvin_track` | `trend` = `worse` |
| C10 | E0742 | negative | `--dc` with config without dc items | exit 1, `error E0742: kelvin --dc needs [[dc_source]] and [[dc_sink]] items in the config` |
| C11 | E0743 | negative | shunt without dc_element | exit 1, `error E0743: kelvin 'k1': no dc_element for shunt R1` |
| C12 | R1 | negative | source current 0 | `error_pct` = null, warning `shunt R1: no current; error not defined` |

## Required tests

- all tests of `lohuwika-layout`; `cargo clippy -p lohuwika-layout -- -D warnings`; `cargo fmt --check`.

## Done when

- All checks pass on Windows and Linux. dc solver tests unchanged and passing. Example table in `docs/layout/kelvin.md` comes from the R3 test run.
