# 111 - More calculators: wire, shunt, ripple, decoupling - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `calc wire --current 10 --length 5 --max-drop 3% --voltage 12 --round-trip` | 6 mm², drop 0.287 V ±1 % (4 mm² would give 0.431 V > 0.36 V); AWG 10 printed (5.26 mm², 0.328 V ≤ 0.36 V), not AWG 9 |
| C2 | R1 | negative | `calc wire --current 1000 --length 100 --max-drop 0.1` | exit 1, `error E1390: no standard cross-section up to 240 mm² meets the drop of 0.1 V` |
| C3 | R1 | negative | `--max-drop 3%` without `--voltage` | exit 2, `error E1391: --max-drop in % needs --voltage` |
| C4 | R2 | positive | `calc awg --awg 12` | 3.31 mm² ±1 %, diameter 2.053 mm ±1 % |
| C5 | R2 | negative | `calc awg --mm2 0` | exit 2, `error E1080: --mm2 must be > 0` |
| C6 | R3 | positive | `calc shunt --current 10 --range 50m` | 5 mΩ, 0.5 W, rating 1 W |
| C7 | R3 | negative | `calc shunt --current -1 --range 50m` | exit 2, `error E1080: --current must be > 0` |
| C8 | R4 | positive | `calc ripple --vin 12 --vout 5 --f 500k --l 10u` | 0.583 A ±1 % |
| C9 | R4 | negative | `--vin 5 --vout 12` | exit 2, `error E1392: buck needs --vout below --vin` |
| C10 | R5 | positive | `calc decap --i-step 1 --dv 50m --t 1u` | 20 µF |
| C11 | R5 | negative | `--dv 0` | exit 2, `error E1080: --dv must be > 0` |
| C12 | R6 | positive | every tool with `--json` | valid JSON, same values |
| C13 | R6 | negative | temp copy of `calc.md` with a broken link | link check fails and names it |

## Required tests

- `all`

## Done when

- All checks pass; docs and CHANGELOG (Y).
