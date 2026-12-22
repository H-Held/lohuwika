# 069 - CLI calculators `lohuwika calc` - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `calc trace-width --current 2` | width equals IPC-2221 hand value ±0.01 mm |
| C2 | R2 | positive | `calc divider --vin 12 --vout 3.3 --series E24` | pair with error < 1 %, error printed |
| C3 | R3 | positive | `calc rc --r 1k --c 1u` | τ 1.000 ms, f 159.2 Hz |
| C4 | R4 | positive | `calc led --vs 5 --vf 2 --i 10m --series E12` | 330 Ω (next E12 ≥ 300 Ω), current 9.09 mA ±1 %, power 27.3 mW ±1 % |
| C5 | R5 | positive | `calc via --drill 0.3` | resistance 1.24 mΩ ±5 %, current 0.84 A ±5 % |
| C6 | R6 | positive | any tool `--json` | valid JSON with same values |
| C7 | R3 | negative | `calc rc --r 1k` | exit 2, `error: calc rc needs --c` (or `--f`) |
| C8 | R1 | negative | `calc trace-width --current -1` | exit 2, `error E1080: --current must be > 0` |
| C9 | R2 | negative | `calc divider --vin 3 --vout 5` | exit 2, `E1081` |
| C10 | R4 | negative | `calc led --vs 2 --vf 3 --i 10m` | exit 2, `error E1082: --vs must be above --vf` |
| C11 | R5 | negative | `calc via --drill 0` | exit 2, `error E1080: --drill must be > 0` |
| C12 | R6 | negative | `calc rc --r 4k7x --c 1u` | exit 2, `error: --r: cannot read value '4k7x'` |
| C13 | R7 | positive | link check `docs/api/calc.md` | all links valid |
| C14 | R7 | negative | temp copy of `docs/api/calc.md` with one broken link, link check | check fails and names the link |

## Required tests

- `all`

## Done when

- All checks pass.
