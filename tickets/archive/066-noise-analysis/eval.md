# 066 - Noise analysis `.noise` - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2, R3 | positive | 1 kΩ from `out` to 0, input `I1 out 0` (current source, so the resistor is not shorted), 27 °C | `onoise` 4.07 nV/√Hz ±1 % |
| C2 | R4 | positive | RC 1 kΩ / 1 nF, 1 Hz–100 MHz | integrated noise √(kT/C) = 2.03 µV ±2 % |
| C3 | R2 | positive | diode `n=1` biased with current source `I1` = 1 mA (the input), output across the diode | `onoise` = √(2qI)·(0.02585 V/I) = 17.9 pA/√Hz · 25.85 Ω = 0.463 nV/√Hz ±2 % |
| C4 | R3 | positive | `--noise-detail` | contributions sum (power) equals total ±0.1 % |
| C5 | R1 | negative | input = resistor name | exit 1, `error E1170: .noise: 'R1' is not an independent source` |
| C6 | - | negative | circuit with gain 0 at one frequency | `inf` in `inoise`, notice line, exit 0 |
| C7 | R2 | negative | capacitor-only network driven by source | `onoise` 0 (capacitors add no noise) |
| C8 | R3 | negative | without `--noise-detail` | no contribution columns |
| C9 | R1 | negative | `fstart` 0 | exit 1, `error E1171: .noise: fstart must be > 0` |
| C10 | R4 | negative | check of C2 fed a value 10 % above √(kT/C) | rejected |

## Required tests

- `all`

## Done when

- All checks pass.
