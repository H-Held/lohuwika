# 016 - Sources and storage: lab supply, batteries, solar panel, wind turbine - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../docs/TESTING.md). New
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
| C1 | R1 | positive | libcheck command | exit 0; 8 ids with `generic_` prefix; each CSV has SPDX and `# Source:` line |
| C2 | R1 | negative | Temp library with a CSV lacking the `# Source:` line | libcheck reports it with its existing code, exit 1 |
| C3 | R2 | positive | Generated test: each parameter at `min` and `max` (1 s tran) | no engine error, outputs finite |
| C4 | R4,R5 | positive | Lab supply 12 V, 1 A limit, 100 Ohm load | `v_out` = 12 * 100/(100+0.005) within 0.1 %; `mode` = 1 |
| C5 | R5 | positive | Same supply, 5 Ohm load (CC region) | `i_out` = 1 A within 2 %; `mode` = 2; `v_out` = `i_out`*5 |
| C6 | R5 | negative | Crossover: loads 20, 14, 12, 10, 5 Ohm (v_set/i_limit = 12 Ohm), one `.tran` each | `i_out` never exceeds `i_limit` * 1.02 |
| C7 | R5 | positive | `.stim v_set steps 0:0 1m:10`, load 100 Ohm | slew time 0 -> 10 V = 1 ms within 5 %; edges start within 1 ns of 1 ms |
| C8 | R5 | negative | `enable` 0 | `|i_out|` < 1 nA with a 100 Ohm load, `mode` = 0 |
| C9 | R6 | negative | External 20 V source forced onto 12 V output, `sink_current` 0 | `i_out` >= -1 uA (no sinking) |
| C10 | R6 | positive | Same with `sink_current` 0.5 A | `i_out` between -0.5 A and -0.49 A |
| C11 | R4 | negative | `.stim v_set constant -3` | clamped to 0 V, `W0260 drive 'v_set' of 'X1' clamped to [0, 60] <n> times` |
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
| C31 | R14 | positive | Solar, STC (1000 W/m2, 25 degC), reference module `voc` 37 V, `isc` 9 A, `vmp` 30 V, `imp` 8.3 A, 60 cells; voltage source PWL 0 to 40 V in `.tran` | `v_mod` at `i_mod` = 0 is `voc` within 0.5 %; `i_mod` at 0 V = `isc` within 0.5 %; max `p_mod` = `vmp*imp` within 2 % at `v_mod` = `vmp` within 3 % |
| C32 | R14 | positive | `irradiance` 200 | short-circuit current = `isc`*0.2 within 1 %; `voc` equals reference.json (diode formula) within 1 % |
| C33 | R14 | positive | `cell_temp` 50 degC | `voc` equals reference.json within 1 %; `isc` = `isc*(1+tc_isc*25)` within 0.5 % |
| C34 | R14 | negative | `vmp` >= `voc` | error names the relation `vmp < voc`; exact text recorded in `PROGRESS.md` and asserted; no CSV |
| C35 | R14 | negative | `irradiance` 0 | `i_mod` <= 1 nA at 0 V (dark diode only), `p_mod` <= 0 within 1e-6 W for forward bias test; no power generated |
| C36 | R15 | positive | `+shading`, `shade_3` = 0 | max `p_mod` between 0.60 and 0.67 of unshaded max; `n_bypass` = 1 at the maximum power point |
| C37 | R15 | negative | `+shading`, `shade_k` = 1 for all | `n_bypass` = 0 along the whole sweep up to `vmp`; result equals unshaded within 1 % |
| C38 | R16 | positive | STC, at `vmp` | `efficiency` = `p_mod / (1000 * area) * 100` within 0.5 % |
| C39 | R17,R18 | positive | Wind turbine from standstill, 8 m/s, 50 Ohm resistive load, 300 s | `tsr` > 5 and speed settles (change < 0.5 % over 10 s); `p_aero` = 0.5*rho*pi*R^2*v^3*`cp` within 0.1 % at every point with `tsr` >= 0.5 |
| C40 | R18 | positive | Same, energy at steady state | `p_aero` = `p_gen_elec + p_loss_gen + p_friction` within 1 % |
| C41 | R18 | negative | `cp_max` 0.7 | `error[E0202]: parameter 'cp_max' = 0.7 outside [0, 0.593]` |
| C42 | R18 | negative | `wind_speed` 0 | `speed_rotor` = 0 and `p_aero` = 0 for the whole run (no start from nothing) |
| C43 | R18 | positive | `+power_limit` with `p_rated` 500 W, wind 14 m/s, 1 Ohm load, 120 s | `p_aero` <= 500 W * 1.01 for the whole run |
| C44 | R18 | negative | `+power_limit` not set, same wind and load | `p_aero` exceeds 500 W (limit is really optional) |
| C45 | R19 | positive | Turbine 8 m/s ramp 8 -> 12 m/s in 10 s (`.stim ramp`) | `e_out_wh` = integral of `v_out*i_out` within 0.5 %, monotonic non-decreasing |
| C46 | R18 | negative | `+rectifier`, generator voltage below 0.8 V | `i_out` = 0 within 1 uA (diode blocks) |
| C47 | R2 | negative | Lab supply `r_out=0` | `error[E0202]: parameter 'r_out' = 0 outside [...]` |
| C48 | R3 | positive | NMC discharge 1 A | `i_batt` = +1 A, `p_batt` > 0 (= `v_term * i_batt` within 0.1 %) |
| C49 | R3 | negative | NMC charge 1 A | `i_batt` = -1 A, `p_batt` < 0; no sign flip anywhere in the run |
| C50 | R7 | positive | Lab supply run of C4 and C5 | signals `mode`, `v_out`, `i_out`, `p_out` (= `v_out*i_out` within 0.1 %), `v_set_eff`, `i_limit_eff` exist and are finite |
| C51 | R7 | negative | Lab supply, any run in C4..C10 | `mode` takes only the values 0, 1, 2 |
| C52 | R10 | positive | LFP, OCV at soc 0.2 and 0.8 | difference < 0.1 V (flat region); NMC difference > 0.4 V |
| C53 | R10 | negative | LFP pack at 3.9 V per cell (above `v_cell_max` 3.65) | `overvoltage` = 1 |
| C54 | R13 | negative | NMC `soc_init` 0 | `e_remaining_wh` = 0 and never negative; `q_remaining_ah` = 0 |
| C55 | R16 | negative | Solar without `+shading`, full sweep | `n_bypass` = 0 for every point |
| C56 | R17 | negative | Wind turbine `rotor_diameter=0` | `error[E0202]` |
| C57 | R19 | negative | Wind turbine, `wind_speed` 0 for 60 s | `e_out_wh` = 0 within 1e-9 Wh |

## Required tests

- `src016_c01` ... `src016_c57` in `crates/lohuwika-cli/tests/sources.rs` (long ones `speed_medium`, a 30 minute battery run uses large time steps, runtime recorded in `SUMMARY.md`)
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
