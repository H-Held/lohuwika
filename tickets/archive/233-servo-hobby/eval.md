# 233 - Hobby servo - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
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
| C6 | R3 | negative | Probe `s(X1.nothing)` | existing probe error, exit 1 |
| C43 | R3,R8,R16,R19 | positive | Each part, 1 s run in a normal circuit | every signal named in R8, R12, R13, R14, R16, R17, R19 exists as column and is finite; power signs: into the part positive |
| C4 | R2 | negative | Servo `speed_max=0` | `error[E0202]: parameter 'speed_max' = 0 outside [...]` |
| C7 | R5 | positive | Servo, 5 V, 50 Hz pulses of 1.5 ms | after settling `angle` = 90 deg +- `deadband` (0.5 deg); `pulse_width` = 1.5 ms +- 1 us |
| C8 | R5 | negative | Pulse 0.2 ms after valid 1.5 ms pulses | `pulse_valid` = 0, `angle_target` unchanged (90 deg) |
| C9 | R5 | negative | Supply 3 V (< `v_min_operate`), pulse 2 ms | `state` = 3, `angle` unchanged at start value |
| C10 | R5 | positive | Pulse width 2.6 ms (above valid max) then 2.0 ms | 2.6 ms ignored; 2.0 ms gives target `angle_range` (180 deg) |
| C11 | R6 | positive | Step from 1.0 ms to 2.0 ms, no load | time from first motion to `angle` = 162 deg (90 %) within 5 % of 162 / `speed_max` = 0.54 s |
| C12 | R6 | negative | `load_torque` 1.5 x `t_stall` at 90 deg target | `state` = 2, `|error|` > 5 deg after 1 s |
| C13 | R7 | positive | Holding (no motion) | `i_supply` = `i_idle` within 1 %; moving at `speed_max`: `i_idle + i_move_max` within 2 % |
| C14 | R7 | negative | Stalled with load = 3 x `t_stall` | `i_supply` = `i_idle + i_stall` within 2 % (share capped at 1, limit checked) |
| C44 | R4 | positive | Servo with `pulse_min` 0.6 ms, `pulse_max` 2.4 ms, `angle_range` 270, pulse 1.5 ms | `angle_target` = 135 deg within 0.1 deg |
| C45 | R4 | negative | Servo `angle_range=0` | `error[E0202]: parameter 'angle_range' = 0 outside [...]` |
| C46 | R8 | negative | Servo 5 s run with random pulses 0.1 .. 3 ms | `state` only takes 0, 1, 2, 3 and `pulse_valid` only 0 or 1 (limits checked); no NaN |

## Required tests

- `ctl233_c04` ... `ctl233_c46` in `crates/lohuwika-cli/tests/controls.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
