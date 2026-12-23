# 017 - Motors as generators: DC, BLDC, e-scooter hub motor - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Reference values by
`crates/lohuwika-cli/tests/data/generator/reference.py` into `reference.json`
(force balance, coast-down, open-circuit voltages).

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika-libcheck check --deny-warnings library/
./target/release/lohuwika library-test library/
```

Test motors: DC `r_winding` 1.2, `k_e`=`k_t` 0.03, `friction` 1e-5, `inertia` 1e-4.
BLDC 3ph `k_e` 0.05, `r_phase` 0.2, `l_phase` 100 uH, `pole_pairs` 4.
Hub: defaults of the rd, bus = `generic_battery_li_nmc` 10s1p 4 Ah (36 V nominal) from LoHuWiKa#016.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | DC `+speed_input`, `shaft_speed` 300 rad/s, open terminals | open-circuit terminal voltage = `k_e*300` = 9 V within 0.5 % |
| C2 | R1 | positive | Same, load 4 Ohm | `i` = 9/(1.2+4) = 1.731 A within 0.5 %; `mode` = 1; `p_el` negative |
| C3 | R7 | positive | Same, efficiency | `-p_el_load / p_shaft` equals reference.json within 1 %; `p_shaft = p_el_load + p_loss_cu + p_loss_fric` within 0.5 % |
| C4 | R1 | negative | Without `speed_input`, `shaft_speed` set but `shaft_torque` 0 | `shaft_speed` has no effect: rotor stays at 0 within 1e-9 rad/s, `mode` = 2 |
| C5 | R1 | positive | DC free-running, `shaft_torque` 0.05 N*m into a 4 Ohm load, 5 s | steady speed = reference.json within 1 %; `mode` = 1; closure R6 within 0.5 % |
| C6 | R1 | negative | `.stim shaft_torque constant 500` | clamped to 100, `W0260 drive 'shaft_torque' of 'X1' clamped to [-100, 100] <n> times` |
| C7 | R1 | positive | Existing DC checks of LoHuWiKa#014 and old reference tests | pass, tolerances unchanged |
| C8 | R2 | positive | BLDC 3ph (`sine`), 400 rad/s, open terminals | phase EMF peak = `k_e*400` = 20 V within 0.5 %; `v_ll_uv` peak = sqrt(3)*20 within 0.5 % |
| C9 | R2 | positive | BLDC 3ph (`trapezoid`) | `e_u` flat top width 120 +- 2 electrical degrees, plateau = `k_e*400` within 0.5 % |
| C10 | R7 | positive | BLDC 3ph + 6-diode bridge + 10 Ohm load at 400 rad/s | mean DC voltage = reference.json within 3 %; `p_shaft = p_load + p_loss_cu + p_diode + p_loss_fric` within 1 % |
| C11 | R2 | negative | BLDC 3ph phase `w` open (not connected) | no crash; `i_w` = 0 within 1 nA; torque pulsates (pk-pk > 20 % of mean) |
| C12 | R2 | negative | `emf_shape=square` | `error[E0202]` or existing enum error text (recorded) |
| C13 | R4 | positive | Hub 36 V bus (lab supply 36 V), `throttle` 0.5, flat, until steady | `speed_kmh` = reference.json (force balance) within 1 % |
| C14 | R9 | positive | Hub `v_init_kmh` 20, throttle 0, brake 0, 60 s | speed vs time = reference.json coast-down within 1 % |
| C15 | R4 | positive | Hub from 20 km/h, `brake` 1, battery bus (SoC 0.5, 4 Ah) | `regen_active` = 1, `i_bus` < 0 (into battery), battery `soc` rises, `p_regen` > 0; `i_bus` >= -`i_bus_charge_max` (8 A) |
| C16 | R6 | positive | C15 until 5 km/h | energy closure over the run within 2 % (see R6 formula) |
| C17 | R4 | negative | `v_bus_regen_max` 38 V with battery above 38 V | `p_regen` = 0, `regen_limited` = 1, all braking in `p_brake_mech` |
| C18 | R4 | negative | `-regeneration` | `p_regen` = 0 for the whole run; `i_bus` >= 0 |
| C19 | R4 | negative | `throttle` 0.5 and `brake` 1 at the same time | motor force negative (braking), `regen_active` = 1, `torque_motor` <= 0 (brake wins) |
| C20 | R4 | negative | `i_bus_charge_max` 8 A: check limit while brake 1 at 25 km/h | `min(i_bus)` >= -8.0 A - 1 mA; excess braking shows in `p_brake_mech` > 0 |
| C21 | R8 | positive | Small battery 0.5 Ah NMC (limit 0.5 A) and `i_bus_charge_max` 8 A | battery `charge_violation` = 1 during regen (visible) |
| C22 | R8 | negative | Same, `i_bus_charge_max` 0.4 A | `charge_violation` = 0 for the whole run |
| C23 | R4 | positive | `+cruise`, `.stim speed_ref_kmh profile urban_scooter_drive`, 600 s | RMS of `speed_kmh - ref` <= 1.5 km/h; `e_regen_wh` > 0; closure R6 within 2 % over the run; wall time recorded in `SUMMARY.md` |
| C24 | R4 | negative | `+cruise`, reference above physical limit (60 km/h with `i_motor_max` 20 A) | `speed_kmh` stays below reference, `i_motor` <= `i_motor_max` + 1 mA at all times |
| C25 | R5 | positive | Each signal of R5 | exists as column, finite for the C23 run |
| C26 | R5 | negative | Probe `s(X1.nothing)` | existing probe error, exit 1 |
| C27 | R3 | negative | `wheel_diameter=0` | `error[E0202]` |
| C28 | R3 | negative | `vehicle_mass=0` | `error[E0202]` |
| C29 | R3 | negative | Bus open (`v_bus` < 1 V) | `i_bus` = 0 within 1 uA, no NaN, vehicle coasts (compare C14 within 2 %) |
| C30 | R4 | positive | Slope `grade` 5 %, throttle 0.3, steady | speed = reference.json within 1 % (force balance with `m*g*sin(a)`) |
| C31 | R3 | positive | Hub `wheel_diameter` 0.4 and 0.25, throttle 0.5, flat, steady | each `speed_kmh` = reference.json within 1 %; ratio 1.53 within 2 % |
| C32 | R6 | negative | Test copy of the hub part with `p_loss_cu` doubled; run C16 | closure check fails (the test asserts failure and a closure error > 2 %) |
| C33 | R7 | negative | BLDC 3ph driven at 400 rad/s, all phases open | `p_el` = 0 within 1 nW; `p_shaft` = `p_loss_fric` within 0.5 % |
| C34 | R9 | negative | Hub at 0 km/h, flat, throttle 0, brake 0, 60 s | `speed_ms` stays 0 within 1e-9 (no creeping); on `grade` 10 % it rolls backwards and `speed_ms` < -0.1 after 10 s |

## Required tests

- `gen017_c01` ... `gen017_c34` in `crates/lohuwika-cli/tests/generator.rs` (C23 `speed_slow`, others `speed_medium` or fast)
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
