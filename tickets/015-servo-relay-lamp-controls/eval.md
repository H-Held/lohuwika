# 015 - Servo, relay, lamps, LED, push button, potentiometer - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Reference values computed by
`crates/lohuwika-cli/tests/data/controls/reference.py` into `reference.json`.

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika-libcheck check --deny-warnings library/
./target/release/lohuwika library-test library/
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | libcheck command above | exit 0; 7 part ids present with `generic_` prefix |
| C2 | R1 | negative | Temp library copy with part id `servo_vendor_x` | libcheck fails on the existing id rule, exit 1 |
| C3 | R2 | positive | Generated test: every adjustable parameter at `min` and at `max`, 1 ms tran | no engine error, outputs finite |
| C4 | R2 | negative | Servo `speed_max=0` | `error[E0202]: parameter 'speed_max' = 0 outside [...]` |
| C5 | R2 | positive | Existing LED and strip reference tests | `library-test` PASS, tolerances in part files unchanged |
| C6 | R3 | negative | Probe `s(X1.nothing)` | existing probe error, exit 1 |
| C7 | R5 | positive | Servo, 5 V, 50 Hz pulses of 1.5 ms | after settling `angle` = 90 deg +- `deadband` (0.5 deg); `pulse_width` = 1.5 ms +- 1 us |
| C8 | R5 | negative | Pulse 0.2 ms after valid 1.5 ms pulses | `pulse_valid` = 0, `angle_target` unchanged (90 deg) |
| C9 | R5 | negative | Supply 3 V (< `v_min_operate`), pulse 2 ms | `state` = 3, `angle` unchanged at start value |
| C10 | R5 | positive | Pulse width 2.6 ms (above valid max) then 2.0 ms | 2.6 ms ignored; 2.0 ms gives target `angle_range` (180 deg) |
| C11 | R6 | positive | Step from 1.0 ms to 2.0 ms, no load | time from first motion to `angle` = 162 deg (90 %) within 5 % of 162 / `speed_max` = 0.54 s |
| C12 | R6 | negative | `load_torque` 1.5 x `t_stall` at 90 deg target | `state` = 2, `|error|` > 5 deg after 1 s |
| C13 | R7 | positive | Holding (no motion) | `i_supply` = `i_idle` within 1 %; moving at `speed_max`: `i_idle + i_move_max` within 2 % |
| C14 | R7 | negative | Stalled with load = 3 x `t_stall` | `i_supply` = `i_idle + i_stall` within 2 % (share capped at 1, limit checked) |
| C15 | R9,R10 | positive | Relay: ramp coil voltage 0 to `2*v_pull_in` at 1 V/s, then back | pull-in when `coil_current` first >= `v_pull_in / r_coil` (state change time error <= 1 ns); `contact_closed` goes 1 exactly `t_operate` later (+- 1 ns); drop-out at `<= v_drop_out / r_coil`, contact opens `t_release` later |
| C16 | R10 | negative | Coil voltage between `v_drop_out` and `v_pull_in` from released start | relay stays released (hysteresis), `contact_closed` = 0 all run |
| C17 | R10 | positive | `coil_current` step response | `L/R` time constant within 2 % |
| C18 | R9 | negative | `v_drop_out` >= `v_pull_in` | error with exact text recorded in `PROGRESS.md` and tested (`E0202` or the library-test negative text) |
| C19 | R11 | positive | `+bounce`, `bounce_count` 3, `seed` 5, twice | contact has 1 + 6 transitions within `bounce_time` after the switch, ends closed; both runs byte-identical |
| C20 | R11 | negative | Same, `seed` 6 | transition times differ from seed 5 in at least 1 transition |
| C21 | R12 | positive | Relay, contact carries 1 A, `r_on` 20 mOhm | `v_contact` = 20 mV within 1 %; `p_contact` = 20 mW within 1 % |
| C22 | R12 | negative | Contact carries 2 x `i_contact_max` | `contact_overload` = 1; below the limit it is 0 for the whole run |
| C23 | R13 | positive | LED `+datasheet_point`, `v_f` 2.2 V, `i_f` 10 mA, source 10 mA | `v_f_now` = 2.2 V within 5 mV |
| C24 | R13 | negative | LED default (feature off) | `i_s` parameter used: result equals old test value (2.04 V +- 50 mV) |
| C25 | R13 | positive | LED `+thermal`, `r_th` 200 K/W, 20 mA, 25 degC ambient | `temp_junction` = 25 + `p_el` * 200 within 1 %; `v_f_now` lower than without thermal by `tc_vf` * rise within 10 % |
| C26 | R13 | negative | LED `r_th` negative | `error[E0202]` |
| C27 | R14 | positive | Strip 12 V, 1 m, `dim` 1 | `p_total` = `V * i_total`; `p_led + p_rail` = `p_total` within 0.5 % |
| C28 | R14 | negative | `.stim X1 dim constant 1.5` | clamped to 1, `W0260 drive 'dim' of 'X1' clamped to [0, 1] <n> times` |
| C29 | R15 | positive | Lamp 12 V / 21 W, steady at 12 V | `power` = 21 W within 1 %; `resistance` = hot value within 1 % |
| C30 | R15 | positive | Cold start (pulse 0 to 12 V at t=0) | peak `current` = `cold_ratio` x rated current within 3 % |
| C31 | R15 | negative | `cold_ratio` 20 (> max 16) | `error[E0202]: parameter 'cold_ratio' = 20 outside [8, 16]` |
| C32 | R16 | positive | Filament temperature at rated power | `temp_filament` = `T_r` (formula R15) within 1 % |
| C33 | R17 | positive | Button, `.stim X1 pressed steps 0:0 1m:1 5m:0` | `contact_closed` 1 from 1 ms to 5 ms (edges within 1 ns); `v_contact` = I * 20 mOhm within 1 % |
| C34 | R17 | negative | `pressed` ramp up to 0.5 only | stays open (threshold 0.6), `n_transitions` = 0 |
| C35 | R17 | positive | `normally_closed=true` | closed while `pressed` = 0, open while pressed |
| C36 | R17 | negative | `+bounce` with `bounce_count` 0 | `error[E0202]` (min 1) |
| C37 | R18 | positive | Pot 10 kOhm linear, 5 V across `a`-`b`, `position` 0.3, no load | `v_wiper` = 5 * (1 - 0.3) within 0.1 % (ends and `r_end` considered per formula) |
| C38 | R18 | positive | `log_audio`, `position` 0.5, 10 kOhm load on wiper | `v_wiper` equals reference.json (f = 0.0909) within 0.1 % |
| C39 | R18 | negative | `.stim X1 position constant 1.5` | clamped, `W0260 drive 'position' of 'X1' clamped to [0, 1] <n> times` |
| C40 | R18 | negative | `taper=square` | `error[E0202]` (enum choice) or the existing enum error text, recorded |
| C41 | R19 | positive | 10 kOhm, 5 V, `position` 0.5 | `r_aw` = `r_wb` within 0.1 %; `p_total` = 5^2 / 10 kOhm within 1 % |
| C42 | R19 | negative | 60 V across `a`-`b` | `overpower` = 1; at 5 V it stays 0 |
| C43 | R3,R8,R16,R19 | positive | Each part, 1 s run in a normal circuit | every signal named in R8, R12, R13, R14, R16, R17, R19 exists as column and is finite; power signs: into the part positive |
| C44 | R4 | positive | Servo with `pulse_min` 0.6 ms, `pulse_max` 2.4 ms, `angle_range` 270, pulse 1.5 ms | `angle_target` = 135 deg within 0.1 deg |
| C45 | R4 | negative | Servo `angle_range=0` | `error[E0202]: parameter 'angle_range' = 0 outside [...]` |
| C46 | R8 | negative | Servo 5 s run with random pulses 0.1 .. 3 ms | `state` only takes 0, 1, 2, 3 and `pulse_valid` only 0 or 1 (limits checked); no NaN |
| C47 | R16 | negative | Lamp at 0 V for 1 s | `power` = 0, `temp_filament` = ambient within 0.1 K, no negative power |

## Required tests

- `ctl015_c01` ... `ctl015_c47` in `crates/lohuwika-cli/tests/controls.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
