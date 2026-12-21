# 239 - Loop gain: phase margin and gain margin (`.loop`) - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C3 | R3 | positive | loop T(s) = K/(s(1+s/p2)) built from G, C, R with K = 2·p2/3 | crossover at p2/√3, phase margin 60° ±1 |
| C6 | R3 | negative | loop gain always below 0 dB | margins `none`, exit 0 |
| C7 | R5 | positive | link check `docs/api/loop-gain.md` | all links valid; method and limits described |
| C8 | R5 | negative | temp copy with one broken link, link check | check fails and names the link |
| C9 | edge | negative | `.loop` with an unknown probe | existing unknown-probe error, exit 1 |

## Required tests

- `all`

## Done when

- All checks pass.
