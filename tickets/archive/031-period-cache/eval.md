# 031 - Period cache - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). Circuits `pwm_rc.cir` (1 s run) and `astable.cir` (30 s) in `crates/lohuwika-cli/tests/data/steady/`. Reference = same run without `--period-cache`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | Study run for q 1, 3, 10, both circuits | table with hit rates with/without linear correction in `SUMMARY.md` |
| C2 | R1 | negative | Circuit with chaotic/never-repeating state (test circuit) | hit rate < 30 %, cache reported deferred/off, run completes unchanged |
| C3 | R2 | positive | `--period-cache --steady "v(out)"` on PWM | exit 0, `hits` > 0 |
| C4 | R2 | negative | `--period-cache` without `--steady` | `error[E0370]: --period-cache needs --steady <probe>`, exit 2 |
| C5 | R2 | negative | `--cache-q 5` | `error[E0371]: --cache-q must be 1, 3 or 10`, exit 2 |
| C6 | R3 | negative | `--cache-guard 0` | `error[E0372]: --cache-guard must be in (0, 1]`, exit 2 |
| C7 | R3 | positive | Forced deviation injected into one entry (test hook) | guard detects it, entry dropped, `dropped` >= 1, warning W0370 |
| C8 | R3 | negative | No injection | `dropped` = 0 on PWM run |
| C9 | R4 | positive | CSV of cached run | header has `# cache: periods ...`; min/max per period equal reference within 2e-3 |
| C10 | R4 | negative | Run without option | no `# cache` line; CSV byte-identical to Base |
| C11 | R5 | positive | `--progress=json` with cache | last line `patterns.cache.enabled` true, `hits` + `misses` = periods checked, `skipped_periods` > 0 |
| C12 | R5 | negative | Option off | `cache` object is `{"enabled":false,"hits":0,...}` as in #019 C13 |
| C13 | R6 | positive | PWM 1 s, 100 sample points vs reference; median of 3 timed runs each | max error <= 1e-3 rel / 1e-6 abs; cached run at least 3x faster, or `SUMMARY.md` states why not |
| C14 | R6 | positive | Astable 30 s, 100 sample points, each at the same offset from the matching rising edge | max error <= 1e-3 rel / 1e-6 abs; phase error reported and <= 1 % of period |
| C15 | R6 | negative | comparison of C13 fed the reference with one sample moved by twice the tolerance | rejected, names the sample |
| C16 | R2 | negative | `dc.cir` | W0371 `period cache: no recurring pattern, running without cache`, output = Base |

## Required tests

- `cache031_c01` ... `cache031_c16` in `crates/lohuwika-cli/tests/period_cache.rs`; tests of #018, #019, #029, #030 still pass; golden tests.

## Done when

- All checks pass or R1 gives `deferred` (then C1, C2, C10, C12, C16 and the disabled option pass and the rest is documented as not delivered). fmt, clippy, deny, libcheck pass.
