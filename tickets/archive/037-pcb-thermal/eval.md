# 037 - PCB thermal - Eval

## Setup

`cargo build --release --locked -p lohuwika-cli`. Fixtures of 036 plus
`fin.kicad_pcb` (copper strip 100 mm × 10 mm, 70 µm, board width = strip width,
heat source 1 W at one end). Fin config: `emissivity` 0, FR4 in-plane k 0.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R6 | positive | `thermal fin --steady` | temperature rise over ambient along strip matches the analytic fin solution (in test, both faces convecting: h_eff = h + 1/(1/h + t_board/k_through)) within 2 % |
| C2 | R6 | negative | temporary copy: drop convection on one side | C1 test fails |
| C3 | R6 | positive | `fan_asym`, 10 A, 60 s | energy balance error < 10⁻⁶ per step |
| C4 | R4 | positive | `fan_asym`, 10 A, 300 s | branch 1 current at 300 s lower than at 0 s (copper tempco evens currents); still the largest |
| C5 | R4 | negative | same with tempco 0 in config | branch currents at 0 s and 300 s equal within 10⁻⁶ |
| C6 | R5 | positive | `--png-every 60` | 6 PNG files, CSV with columns per pad |
| C7 | R7 | positive | C3 twice | identical CSV |
| C8 | E0911 | negative | strip, 500 A | exit 1, `error E0911: temperature <T> °C at (...) mm; model not valid` |
| C9 | E0912 | negative | `dt = 0` | exit 1, `error E0912: dt must be > 0` |
| C10 | R1 | negative | temporary copy: copper k halved | C1 test fails |
| C11 | R2 | positive | no heat source, ambient 60 °C, `--steady` | every temperature 60.00 ± 0.01 °C |
| C12 | R2 | negative | `fin`, `h = 0`, `emissivity = 0`, `--t-end 10` | stored energy equals input within 10⁻⁶ (nothing leaves to ambient) |
| C13 | R3 | positive | `[[heat_source]]` 1 W on a part, `--t-end 10` | energy input of the balance = Joule loss + 1 W · 10 s within 10⁻⁶ |
| C14 | R3 | negative | `[[heat_source]]` on ref `X9` | exit 1, `error E0703: unknown ref 'X9'` |
| C15 | R5 | negative | run without `--png-every` | no PNG file written |
| C16 | R7 | negative | temporary copy: wall clock time written into the CSV | C7 test fails |
| C17 | R8 | positive | `--view v.html` | viewer has the temperature overlay and a time slider over the saved steps |
| C18 | R8 | negative | run without `--view` | no HTML file written |

## Required tests

- all tests of `lohuwika-layout`. Long cases (> 2 s) in `speed_medium`.

## Done when

- All checks pass on Windows and Linux. Runtime of C4 in `SUMMARY.md`.
