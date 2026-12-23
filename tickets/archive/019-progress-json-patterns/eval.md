# 019 - Progress output `--progress=json` with pattern and cache info - Eval

## Setup

Windows GNU: linker as in [TESTING.md](../../../docs/TESTING.md). New
`CARGO_TARGET_DIR`. Circuits from LoHuWiKa#018 (`tests/data/steady/`); this ticket adds `singular.cir` there (two voltage sources in parallel).

```sh
cargo build --release --locked -p lohuwika-cli
./target/release/lohuwika run --progress=json --progress-interval 0.01 --steady "v(out)" tests/data/steady/buck.cir -o buck.csv 2> progress.jsonl
```

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1,R2 | positive | Command above | `progress.jsonl` has >= 3 lines; each has `schema`=1 and `event` in `start`, `progress`, `done` |
| C2 | R1 | negative | `--progress=xml` | `error[E0340]: --progress: unknown mode 'xml' (use none or json)`, exit 2, no CSV |
| C3 | R1 | negative | `--progress-interval 0` | `error[E0341]: --progress-interval must be > 0`, exit 2 |
| C4 | R1 | positive | `--progress=none` and no option | stderr has no JSON lines |
| C5 | R3 | positive | Every line of C1 parsed with `serde_json` | all parse; `t`, `steps`, `rejected`, `newton_iters`, `wall_s` non-decreasing; `fraction` within [0, 1] |
| C6 | R3 | negative | Deliberately corrupted copy of the file (one line truncated) in the test | the checker function reports the line number and fails (the test asserts this) |
| C7 | R2 | positive | Last `progress` line before `done` | `fraction` >= 0.9 on a run of >= 1 s wall (test circuit long enough) or `done.fraction` = 1; `eta_s` is `null` before `fraction` 0.01 / 1 s wall and a number after |
| C8 | R2 | negative | Run shorter than 1 s wall | `eta_s` is `null` in every line |
| C9 | R4 | positive | C1 | first line `start` with `t_stop`, `nodes`, `elements`, `version`; last line `done` with `status` `ok` and totals equal to the last counters |
| C10 | R4 | negative | Circuit that fails (singular matrix, `tests/data/steady/singular.cir`) | last line `done` with `"status":"error"`, `code` and `message` equal to stderr error; exit code equals run without `--progress` |
| C11 | R5 | positive | C1 | `patterns.enabled` true; early lines `searching`; later `settled` with `period_s` within 1e-3 of 10 us and `settled_at_s` equal to the `steady:` line of LoHuWiKa#018 |
| C12 | R5 | negative | No `--steady` | every line has `patterns.enabled` false, `"status":"off"`, `period_s` null, `edges_seen` 0 |
| C13 | R5 | positive | Any run | `patterns.cache` is `{"enabled":false,"hits":0,"misses":0,"recomputed":0,"dropped":0}` in every line |
| C14 | R5 | negative | `dc.cir` with `--steady auto` | last `patterns.status` = `no_pattern`; run succeeds, exit 0 |
| C15 | R6 | positive | CSV with and without `--progress=json` | byte-identical for the 5 bench circuits and `buck.cir` |
| C16 | R6 | negative | Benchmark `bench_rc_ladder_100`, median of 5, release | slower than without option by at most 1 %; test fails above (limit checked) |
| C17 | R1 | negative | stderr closed (`2>&-` or pipe closed after first line) | run completes, CSV complete, exit 0, no panic |
| C18 | R4 | positive | Run with `t_stop` shorter than the interval | file has exactly `start` and `done` |
| C19 | R7 | positive | `docs/integration/PROGRESS_JSON.md` exists; test extracts the field names of an example line and compares them with the doc table | equal |
| C20 | R7 | negative | Remove one documented field from a copy of the doc in the test | the comparison reports the missing field (test asserts) |

## Required tests

- `prog019_c01` ... `prog019_c20` in `crates/lohuwika-cli/tests/progress.rs`
- Golden test, CLI golden test unchanged and passing; tests of LoHuWiKa#018 still pass.

## Done when

- All checks and required tests pass; fmt, clippy, deny, libcheck commands of TESTING.md pass.
- Every new E-code has an `explain` text and a negative test.
