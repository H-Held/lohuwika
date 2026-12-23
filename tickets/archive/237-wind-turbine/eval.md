# 237 - Wind turbine with generator - Eval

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
| C1 | R1 | positive | libcheck command | exit 0; 8 ids with `generic_` prefix; each CSV has SPDX and `# Source:` line |
| C3 | R2 | positive | Generated test: each parameter at `min` and `max` (1 s tran) | no engine error, outputs finite |
| C39 | R17,R18 | positive | Wind turbine from standstill, 8 m/s, 50 Ohm resistive load, 300 s | `tsr` > 5 and speed settles (change < 0.5 % over 10 s); `p_aero` = 0.5*rho*pi*R^2*v^3*`cp` within 0.1 % at every point with `tsr` >= 0.5 |
| C40 | R18 | positive | Same, energy at steady state | `p_aero` = `p_gen_elec + p_loss_gen + p_friction` within 1 % |
| C41 | R18 | negative | `cp_max` 0.7 | `error[E0202]: parameter 'cp_max' = 0.7 outside [0, 0.593]` |
| C42 | R18 | negative | `wind_speed` 0 | `speed_rotor` = 0 and `p_aero` = 0 for the whole run (no start from nothing) |
| C43 | R18 | positive | `+power_limit` with `p_rated` 500 W, wind 14 m/s, 1 Ohm load, 120 s | `p_aero` <= 500 W * 1.01 for the whole run |
| C44 | R18 | negative | `+power_limit` not set, same wind and load | `p_aero` exceeds 500 W (limit is really optional) |
| C45 | R19 | positive | Turbine 8 m/s ramp 8 -> 12 m/s in 10 s (`.stim ramp`) | `e_out_wh` = integral of `v_out*i_out` within 0.5 %, monotonic non-decreasing |
| C46 | R18 | negative | `+rectifier`, generator voltage below 0.8 V | `i_out` = 0 within 1 uA (diode blocks) |
| C56 | R17 | negative | Wind turbine `rotor_diameter=0` | `error[E0202]` |
| C57 | R19 | negative | Wind turbine, `wind_speed` 0 for 60 s | `e_out_wh` = 0 within 1e-9 Wh |

## Required tests

- `src237_c39` ... `src237_c57` in `crates/lohuwika-cli/tests/sources.rs` (long ones `speed_medium`)
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
