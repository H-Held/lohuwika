# 234 - LED, LED strip, incandescent lamp, potentiometer - Eval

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
| C5 | R2 | positive | Existing LED and strip reference tests | `library-test` PASS, tolerances in part files unchanged |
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
| C37 | R18 | positive | Pot 10 kOhm linear, 5 V across `a`-`b`, `position` 0.3, no load | `v_wiper` = 5 * (1 - 0.3) within 0.1 % (ends and `r_end` considered per formula) |
| C38 | R18 | positive | `log_audio`, `position` 0.5, 10 kOhm load on wiper | `v_wiper` equals reference.json (f = 0.0909) within 0.1 % |
| C39 | R18 | negative | `.stim X1 position constant 1.5` | clamped, `W0260 drive 'position' of 'X1' clamped to [0, 1] <n> times` |
| C40 | R18 | negative | `taper=square` | `error[E0202]` (enum choice) or the existing enum error text, recorded |
| C41 | R19 | positive | 10 kOhm, 5 V, `position` 0.5 | `r_aw` = `r_wb` within 0.1 %; `p_total` = 5^2 / 10 kOhm within 1 % |
| C42 | R19 | negative | 60 V across `a`-`b` | `overpower` = 1; at 5 V it stays 0 |
| C47 | R16 | negative | Lamp at 0 V for 1 s | `power` = 0, `temp_filament` = ambient within 0.1 K, no negative power |

## Required tests

- `ctl234_c05` ... `ctl234_c47` in `crates/lohuwika-cli/tests/controls.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- `lohuwika-libcheck check --deny-warnings library/`

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances not loosened; wrong reference values lead to a decision.
