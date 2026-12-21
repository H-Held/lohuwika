# 065 - AC small-signal analysis `.ac` - Eval

## Setup

`cargo build --release --locked`. Reference values from formulas; optional cross-check with ngspice (not in CI).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R4 | positive | RC low-pass 1 kΩ / 159.15 nF, `.ac dec 20 10 100k` | −3.01 dB ±0.05 at 1000 Hz, phase −45° ±0.5 |
| C2 | R2 | positive | BJT common emitter, gain at 1 kHz | within 2 % of hand formula gm·Rc, gm = Ic/(nf·0.02585 V) with Ic at the OP |
| C3 | R2 | positive | MOSFET common source | within 2 % of gm·Rd |
| C4 | R2 | positive | RLC series resonance | peak at 1/(2π√LC) ±0.5 % |
| C5 | R4 | positive | `--ac-format ri` | `re² + im²` equals mag² within 1e-9 rel |
| C6 | R5 | positive | (if 054 merged) `.meas ac f3db when mag_db(out)=-3` | 1000 Hz ±1 % |
| C7 | R1 | negative | no `ac` source | exit 1, `error E1160: .ac: no source with ac magnitude` |
| C8 | R2 | negative | element model without small-signal form (test model) | exit 1, `E1161` names element and model |
| C9 | R3 | negative | `cargo test`: test model (as C8) whose stamp makes the matrix singular only at 100 Hz, `.ac lin 3 50 150` | error `E1162` naming 100 Hz, exit 1, CSV ends after 50 Hz |
| C10 | R3 | positive | RC ladder 5000 nodes, 100 points | exit 0, < 10 s |
| C11 | R4 | negative | `--ac-format xyz` | exit 2, `error E1163: --ac-format must be db or ri` |
| C12 | R5 | negative | (if 054 merged) `when mag_db(out)=-200` | value `undefined` |

## Required tests

- `all`

## Done when

- All checks pass, transient golden results unchanged.
