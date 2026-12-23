# 016 - Batteries: Li-ion, LiFePO4, lead acid, NiMH, alkaline - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Reference numbers by
`crates/lohuwika-cli/tests/data/sources/reference.py` into `reference.json`
(analytic formulas of the rd, OCV values read from the shipped CSV).

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika-libcheck check --deny-warnings library/
./target/release/lohuwika library-test library/
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | libcheck command | exit 0; the ids of the ticket with `generic_` prefix; each CSV has SPDX and `# Source:` line |
| C2 | R1 | negative | Temp library with a CSV lacking the `# Source:` line | libcheck reports it with its existing code, exit 1 |
| C3 | R2 | positive | Generated test: each parameter at `min` and `max` (1 s tran) | no engine error, outputs finite |
| C12 | R8,R9 | positive | NMC 1s1p, 2 Ah, `soc_init` 1, constant current 2 A discharge for 1800 s | `soc` = 0.5 +- 0.002; `q_remaining_ah` = 1.0 +- 0.005 |
| C13 | R8 | positive | NMC 4s2p, 2 Ah cells, 4 A pack current for 1800 s | `soc` = 0.5 +- 0.002; `ocv` = 4 x cell OCV(soc) within 1 mV x 4 |
| C14 | R8 | positive | NMC, 2 A step at t = 0, `soc_init` 0.8 | `v_term` at 1 ms = OCV(0.8) - 2*`r0` within 2 mV; settled (10 x max(r*c)) = OCV(soc) - 2*(r0+r1+r2) within 2 mV |
| C15 | R9 | positive | NMC charge at 0.5 C = 1 A for 1800 s from `soc_init` 0.2, `eta_charge` 0.95 | `soc` = 0.2 + 0.95 * 1800/(3600*2) within 0.002 |
| C16 | R9 | negative | NMC `soc_init` 0 into a 4 Ohm resistor | `soc` never below 0; `v_term` stays between 0 and 0.1 V (cell cannot deliver) |
| C17 | R9 | negative | NMC `soc_init` 1, charge attempt 1 A | `soc` never above 1; `overvoltage` = 1 |
| C18 | R9 | positive | Lead acid 10 Ah, k = 1.2, 10 A discharge 360 s from `soc_init` 1 | `soc` = 1 - 0.1 * 20^0.2 = 0.818 within 1 % |
| C19 | R10 | positive | All 5 batteries: `library-test` | every battery passes its own tests (OCV at soc 0, 0.5, 1 within 1 mV of CSV) |
| C20 | R11 | positive | NMC charge at 0.5 C | `charge_violation` = 0 for the whole run; lead acid 10 Ah charge at 5 A (0.5 C > 0.3 C) gives `charge_violation` = 1 |
| C21 | R11 | negative | NMC charge at 3 C without `protection` | `charge_violation` = 1; current NOT limited: `i_batt` magnitude = 3 C within 1 % |
| C22 | R11 | positive | Same with `+protection`, `t_protect` 1 s | `protect_open` = 1 within 1 ms of the violation; `|i_batt|` < 1 uA while open; closes again after 1 s +- 1 ms if violation gone |
| C23 | R11 | negative | Alkaline primary cell, 5 V above OCV applied | `|i_batt|` < 1 uA for the whole run |
| C24 | R11 | negative | NMC pack discharged to under `v_cell_min` * `cells_series` | `undervoltage` = 1 from that moment on, 0 before |
| C25 | R10 | positive | Alkaline discharge, soc 1 and 0.2 | `r0` effective = `r0*(1 + 2*(1-soc))` within 1 % (from `v_term` step) |
| C26 | R12 | positive | `+temperature`, `cell_temp` -10 degC, 1 A step | `v_term` drop at 1 ms equals `r0*exp(r0_b*(1/263.15 - 1/298.15))` * 1 A within 2 % |
| C27 | R12 | negative | `cell_temp` 100 (max 80) | clamped to 80, `W0260 drive 'cell_temp' of 'X1' clamped to [-40, 80] <n> times` |
| C28 | R8 | negative | `cells_series=201` | `error[E0202]: parameter 'cells_series' = 201 outside [1, 200]` |
| C29 | R8 | negative | `soc_init=1.2` | `error[E0202]` |
| C30 | R13 | positive | Energy: NMC discharge 1800 s at 2 A | `e_remaining_wh` falls by `integral(v_ocv i dt)` within 1 % |
| C48 | R3 | positive | NMC discharge 1 A | `i_batt` = +1 A, `p_batt` > 0 (= `v_term * i_batt` within 0.1 %) |
| C49 | R3 | negative | NMC charge 1 A | `i_batt` = -1 A, `p_batt` < 0; no sign flip anywhere in the run |
| C52 | R10 | positive | LFP, OCV at soc 0.2 and 0.8 | difference < 0.1 V (flat region); NMC difference > 0.4 V |
| C53 | R10 | negative | LFP pack at 3.9 V per cell (above `v_cell_max` 3.65) | `overvoltage` = 1 |
| C54 | R13 | negative | NMC `soc_init` 0 | `e_remaining_wh` = 0 and never negative; `q_remaining_ah` = 0 |

## Required tests

- `src016_c01` ... `src016_c54` in `crates/lohuwika-cli/tests/sources.rs` (long ones `speed_medium`, a 30 minute battery run uses large time steps, runtime recorded in `SUMMARY.md`)
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
