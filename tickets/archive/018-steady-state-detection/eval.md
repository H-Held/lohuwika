# 018 - Steady-state and recurring-pattern detection - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Circuits in `crates/lohuwika-cli/tests/data/steady/`:
`buck.cir` (buck converter, 100 kHz, settles after about 1 ms), `astable.cir`
(multivibrator, about 1 kHz), `pwm_rc.cir` (PWM through RC), `dc.cir` (resistor divider),
`growing.cir` (unstable oscillation: negative resistor with L-C), `square1k.cir` (ideal 1 kHz pulse source).

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika run --steady "v(out)" tests/data/steady/buck.cir -o buck.csv
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1,R4 | positive | `--steady "v(out)"` on `buck.cir` | stderr has `steady: settled at t=... s, period=1e-05 s ...` with period within 1e-3 relative of 10 us; `settled_at_s` after the last 5 % output change time (reference.json) and before run end |
| C2 | R1 | negative | `--steady "v(nothing)"` | `error[E0320]: steady: probe 'v(nothing)' not found`, exit 1, no CSV written |
| C3 | R1 | negative | `--steady-cycles 1` | `error[E0321]: steady: --steady-cycles must be at least 2`, exit 2 |
| C4 | R1 | negative | `--steady-tol 0` | `error[E0321]: steady: --steady-tol must be > 0`, exit 2 |
| C5 | R1 | negative | `--steady-stop` without `--steady` | usage error `--steady-stop needs --steady`, exit 2 |
| C6 | R2 | positive | `--steady auto` on `astable.cir` | picks a node with edges; status settled; period within 1e-3 of the circuit's period (reference.json) |
| C7 | R2 | negative | `--steady auto` on `dc.cir` | `no_pattern`; stderr has `W0320 steady: no recurring pattern on ...: 0 rising edges, 7 needed`; exit 0; CSV equals run without option |
| C8 | R3 | positive | `buck.cir` with `--steady-tol 1e-6` (very strict) | settles later than C1 or `not_settled`; result is consistent: no `settled` before the 1e-6 criterion holds for 3 periods (checked from the CSV by the test) |
| C9 | R3 | negative | `growing.cir` | status `not_settled`, message `steady: not settled, largest change <x> in <metric> over last period`, exit 0 |
| C10 | R3 | negative | Circuit settled with a slow drift (RC with tau 1 s, 1 kHz drive, run 0.5 s), `--steady-tol 1e-6` | not settled at the end of the run; with `--steady-tol 5e-2` settled |
| C11 | R5 | positive | `square1k.cir`, adaptive and `--fixed-step` with 10 us | `period_s` = 1e-3 within 1e-3 relative in both |
| C12 | R6 | positive | `buck.cir --steady "v(out)" --steady-stop` | CSV ends within 1 period after `settled_at_s`; all rows before are byte-identical to the same rows of the run without options |
| C13 | R6 | positive | Same plus `--steady-extra-cycles 5` | CSV ends 5 periods (+- 1 sample) later than C12 |
| C14 | R6 | negative | `--steady-stop` on `dc.cir` with `--steady auto` | no early stop: CSV has all rows, complete run, exit 0 |
| C15 | R7 | positive | Golden test and CLI golden test | unchanged and passing; run without options byte-identical to Base output for the 5 bench circuits |
| C16 | R7 | negative | Run without options on `buck.cir` | no `steady:` line on stderr; no extra allocation measurable: benchmark median of 5 runs within 1 % of Base |
| C17 | R8 | positive | `pwm_rc.cir` `--steady "v(pwm)"` | settled; `period_s` equals PWM period within 1e-3 |
| C18 | R4 | positive | Rust API doc test and unit test `PatternReport` fields on `buck.cir` | `status == Settled`, `edges_seen` >= 2*3+1 |
| C19 | R4 | negative | Same API on `dc.cir` | `status == NoPattern`, `period_s` is NaN or `None` (documented), no panic |
| C20 | R2 | negative | Signal with 2 rising edges only (run too short) | `no_pattern`, W0320 with `2 rising edges, 7 needed` |
| C21 | R5 | negative | `square1k.cir` | `period_s` is not within 1e-3 of 2 ms and not within 1e-3 of 0.5 ms (no sub-/harmonic confusion) |
| C22 | R8 | negative | `buck.cir` with `.tran` stop 0.2 ms (settling needs about 1 ms) | status `not_settled`, message `steady: not settled, largest change <x> in <metric> over last period`, exit 0 |

## Required tests

- `steady018_c01` ... `steady018_c22` in `crates/lohuwika-cli/tests/steady.rs`
- Golden test, CLI golden test, bench checksum of 5 bench circuits equal to Base.

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Every new E-code and W0320 has an `explain` text and a negative test.
