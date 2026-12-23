# 013 - Fit unknown part parameters to measurements - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Needs `generic_motor_dc` from `library/` (exists; LoHuWiKa#014
extends it, check uses only `r_winding`, `k_e`, `k_t`, `inertia` which exist today).

Test data (committed): `motor.cir` = 12 V step on `X1` with true values
`r_winding=3.3`, `k_e=k_t=0.021`, `inertia=2.2e-5`, `friction=1e-6`;
`motor_fit.cir` = same circuit, only `k_t=0.021` and `friction=1e-6` set on `X1`
(not fitted), the rest part defaults; `measurement_clean.csv` = engine result of
`motor.cir` (`current[A]` = `i(X1.Lw)`, `speed[rad/s]` = `v(X1.omega)`, 200
points over 0.5 s); `measurement_noisy.csv` = same plus Gaussian noise of
1 % of each column RMS, seed 1 (script `gen_noise.py` committed, fixed seed).

```sh
./target/release/lohuwika fit motor_fit.cir --library library/ --measurement measurement_clean.csv \
  --param X1.r_winding --param X1.k_e --param X1.inertia \
  --target "i(X1.Lw)=current" --target "v(X1.omega)=speed" -o report.json
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1,R2,R3 | positive | Command above, start values = part defaults (2 Ohm, 0.01, 1e-5) | exit 0; fitted `r_winding` 3.3, `k_e` 0.021, `inertia` 2.2e-5 each within 1 %; `nrmse` of both targets <= 1e-3 |
| C2 | R1 | negative | `--param X1.nothing` | `error[E0290]: unknown parameter 'nothing' for instance 'X1'`, exit 1 |
| C3 | R1 | negative | `--param X9.r_winding` | `error[E0290]: unknown instance 'X9'` |
| C4 | R1 | negative | `--target "v(X1.omega)=wrongcol"` | `error[E0292]: measurement column 'wrongcol' not found in '...'` |
| C5 | R2 | positive | Run C1 twice | `report.json` byte-identical |
| C6 | R2 | positive | Noisy file, same command | each parameter within 5 % of truth; `nrmse` of both targets within 0.5 .. 2 % (noise level 1 %) |
| C7 | R2 | negative | `motor_fit.cir` with `r_winding=7` on `X1`, bounds `--param X1.r_winding=5..10` (truth 3.3 outside) | `at_bound` true for `r_winding`, `W0290` on stderr, `identifiable: false`, no value outside [5, 10] |
| C8 | R3 | positive | Report of C1 | JSON valid, has `"fit_report": 1`, per-parameter `std_err` > 0 and finite, `r2` >= 0.999 per target |
| C9 | R4 | positive | C1 | `stop_reason` is `converged`, `iterations` <= 50 |
| C10 | R4 | negative | `--max-iter 1` | `error[E0295]: no convergence after 1 iterations, cost ...`, exit 1, report still written with `stop_reason: max_iter` |
| C11 | R5 | negative | Test part (tests data) whose output depends only on the product `p*q`; fit `X1.p` and `X1.q` together on 200 points | `W0290 parameter 'X1.p' not identifiable from the data` (and for `q`), `identifiable: false`, exit 0 |
| C12 | R5 | positive | C1 | no `W0290` on stderr, `identifiable: true` |
| C13 | R6 | positive | C1 plus `--write-params fitted.toml` (not existing) | file exists, parses as TOML, contains the 3 fitted values within 1e-9 relative of the report |
| C14 | R6 | negative | Same command again | `error[E0296]: 'fitted.toml' already exists, not overwritten`, file bytes unchanged |
| C15 | R7 | positive | Hashes of netlist, measurement, library before/after C1 | equal |
| C16 | R7 | negative | `--param X1.<non-adjustable parameter>` (test part in tests data) | `error[E0291]: parameter 'X1.<p>' is not adjustable`, hashes equal |
| C17 | R1 | negative | Measurement with 3 points, 3 parameters | `error[E0293]: 3 measurement points for 3 parameters (need at least 4)` |
| C18 | R4 | negative | `--param X1.r_winding=5..2` | `error[E0294]` |
| C19 | R8 | positive | C1 wall time, release build | <= 60 s, recorded in `SUMMARY.md` |
| C20 | R2 | negative | Test part (tests data) with parameter `p` without `min`, used as a resistance; netlist `p=0`, `--param X1.p=0..10` | `error[E0297] simulation failed at start values: <engine message>`, exit 1 |
| C21 | R3 | negative | `-o /nonexistent_dir/report.json` | `error[E0298]: cannot write report '/nonexistent_dir/report.json'`, exit 1, no partial file, inputs unchanged |
| C22 | R8 | negative | Round trip with a measurement made at `r_winding` 50 Ohm, bounds 1..10 | `at_bound` true, `W0290`, `nrmse` of the current target > 0.05 (poor fit is reported, not hidden) |

## Required tests

- `fit013_c01` ... `fit013_c22` in `crates/lohuwika-cli/tests/fit.rs` (C19 as timing check with 60 s limit, class `speed_medium`)
- Golden test and CLI golden test unchanged and passing.

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Tolerances above are not loosened; if one cannot be met, open a decision.
