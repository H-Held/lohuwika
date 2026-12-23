# 012 - Stimulus modes for driving quantities and measurement files - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Test part `generic_test_drive` (test data only, in
`crates/lohuwika-cli/tests/data/stimulus/`): a voltage source whose value is the
drive `x`, signal `s(X1.x)` mirrors it.

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika run --library library/ tests/data/stimulus/ramp.cir
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | Part with `[[drives]]` x, unit V, default 3, min 0, max 10; no `.stim` | `s(X1.x)` = 3 for the whole run |
| C2 | R1 | negative | `[[drives]]` with name `Bad-Name` | existing name-pattern error of the validator (the check records the code it prints), exit 1 |
| C3 | R2 | positive | `.stim X1 x constant 4.5` | `s(X1.x)` = 4.5 exactly |
| C4 | R2 | positive | `.stim X1 x steps 0:1 1m:3 2m:2` | value 1 on [0,1 ms), 3 on [1 ms,2 ms), 2 after; edges within 1 ns |
| C5 | R2 | positive | `.stim X1 x ramp 0 10 1m 3m` | at 2 ms value = 5 within 1e-9 relative; 0 before 1 ms, 10 after 3 ms |
| C6 | R2 | positive | `.stim X1 x pwl file=meas.csv col=speed` | value at a point between samples = linear interpolation, error <= 1e-9 relative |
| C7 | R2 | positive | `.stim X1 x sine 5 2 1k 0`, tran 3 ms | min 3 +- 1e-3, max 7 +- 1e-3, period 1 ms +- 1 us |
| C8 | R2 | positive | `.stim X1 x profile day_irradiance` (drive in W/m2) | value 0 at 06:00 and 18:00, 1000 at 12:00 within 1e-6 relative |
| C9 | R2 | positive | `.stim X1 x random 5 0.5 100 seed=3`, tran 10 s | sample mean within 0.05 of 5, sample std within 5 % of 0.5; run twice gives byte-identical CSV |
| C10 | R2 | negative | `.stim X1 x random 5 0.5 100` | `error[E0266]: random stimulus needs seed` |
| C11 | R2 | negative | `.stim X1 x wobble 1` | `error[E0268]: unknown stimulus mode 'wobble'` |
| C12 | R2 | negative | `.stim X1 y constant 1` (no drive y) | `error[E0267]: unknown drive 'y' for part '...'` |
| C13 | R2 | negative | `.stim X1 x steps 1m:1 0:2` | `error[E0269]` |
| C14 | R3 | positive | C4 with max step 1 ms | value changes within 1 ns of 1 ms and 2 ms |
| C15 | R3 | negative | `ramp 0 10 3m 1m` | `error[E0269]: ramp: t_end <= t_start` |
| C16 | R4 | positive | Drive max 10, `.stim ... constant 12` | `s(X1.x)` = 10, warning `W0260 drive 'x' of 'X1' clamped to [0, 10] <n> times`, n > 0 |
| C17 | R4 | negative | Drive within range for the whole run | no `W0260` on stderr |
| C18 | R5 | positive | `lohuwika-libcheck check --deny-warnings library/` | passes; each `library/profiles/*.csv` has SPDX line and `# Source:` line |
| C19 | R5 | negative | Profile `urban_scooter_drive` on a drive with unit W/m2 | `error[E0265]: drive '...' of '...' needs unit W/m2, profile gives km/h` |
| C20 | R5 | positive | `gusty_wind` twice | byte-identical; mean within 0.5 m/s of 8, min >= 0 |
| C21 | R6 | positive | `speed[rpm]` value 600 | read as 62.83185 rad/s, error <= 1e-6 relative; `v[mV]` 250 -> 0.25 V; `v[km/h]` 36 -> 10 m/s |
| C22 | R6 | negative | Time column 0, 1, 1 | `error[E0260]: measurement '...': time not strictly increasing at row 3` |
| C23 | R6 | negative | Column `x[furlong]` | `error[E0261]: measurement '...': unknown unit 'furlong' in column 'x'` |
| C24 | R6 | negative | Row with one field too few | `error[E0262]` |
| C25 | R6 | negative | Value `nan` | `error[E0263]` |
| C26 | R6 | negative | Missing file | `error[E0264]` |
| C27 | R7 | positive | Reference test with `file`+`column` in `rpm`, probe in rad/s | passes when waveforms match within `abs_tol` |
| C28 | R7 | negative | Same, but file column in `A`, probe in rad/s | unit mismatch error, exit 1 |
| C29 | R8 | positive | Test part with drives x (V) and y (W/m2): one `[[tests]]` per mode (constant, steps, ramp, pwl, sine, profile, random) | `lohuwika library-test` passes |
| C30 | R8 | negative | Measurement file and profile file bytes before/after any run | unchanged (hash equal) |

## Required tests

- `lib012_c01` ... `lib012_c30` in `crates/lohuwika-cli/tests/stimulus.rs` and `crates/lohuwika-libformat/tests/measurement.rs`
- `library_reference_tests`, `library_reference_tests_detects_wrong_value`
- Golden test and CLI golden test unchanged and passing.

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Every new E-code and W0260 has an `explain` text and a negative test.
