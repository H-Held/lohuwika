# 067 - Pole-zero analysis `.pz` and loop gain - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | RC low-pass 1 kΩ / 1 µF | one pole at −159.15 Hz ±0.1 %, no zero |
| C2 | R2 | positive | RLC with known complex poles | poles within 0.1 % |
| C3 | R3 | positive | loop T(s) = K/(s(1+s/p2)) built from G, C, R with K = 2·p2/3 | crossover at p2/√3, phase margin 60° ±1 |
| C4 | R4 | positive | link check of docs | valid |
| C5 | R2 | negative | generated 3000-node ladder | exit 1, `error E1180: .pz: 3000 nodes, limit 2000` |
| C6 | R3 | negative | loop gain always below 0 dB | margins `none`, exit 0 |
| C7 | R1 | negative | `.pz` with unknown node | exit 1, `error E1181: .pz: unknown node '<n>'` |
| C8 | R2 | positive | resistive divider | CSV header only, exit 0 |
| C9 | R4 | positive | link check `docs/api/pole-zero.md` | all links valid |
| C10 | R4 | negative | temp copy of `docs/api/pole-zero.md` with one broken link, link check | check fails and names the link |

## Required tests

- `all`

## Done when

- All checks pass.
