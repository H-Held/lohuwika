# 173 - Summary

- Result: `lohuwika run --shoot auto --steady <signal>` finds the period from the pattern of a signal, takes the exact
  period of a source when it fits, and starts the shooting there. API: `Circuit::find_period`, `FoundPeriod`,
  `ShootStart`, `ShootSettings::start`. Docs: [shooting.md](../../../docs/api/shooting.md#period-from-a-signal-auto).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/173-shooting-auto-period/PROGRESS.md` on the ticket branch, the commit before the
  archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the search runs on the general solver | the compiled one gives no complete state to start from |
| 2026-12-23 | a source counts when 1 to 100 of its periods are within 1e-3 of the detected one; the longest wins | with more, a wrong whole number fits by chance |
| 2026-12-23 | new code E0368: the watched signal moves less than half as much in the solution as in the search | a circuit at rest repeats with every period |
| 2026-12-23 | notice when the solution already repeats after a part of the period | a multiple is a period too, but not a silent one |
| 2026-12-23 | warning beside the error when no source has the detected period | a free-running circuit needs a larger `--shoot-tol` |
| 2026-12-23 | the CSV comment ends with `, iterations=<n>` as in 030 | same information with and without `auto` |
| 2026-12-23 | E0361: `<netlist>: error[E0361]: ...`, exit 1. E0320 keeps the form of 018 (`lohuwika: error E0320: ...`), C7 writes `error[E0320]` | "error of #018 unchanged" |
| 2026-12-23 | `--steady auto` works; `--steady-stop` has no effect, `--steady-extra-cycles` makes the search longer | the search always ends when settled |

## What a wrong detection does

| Case | Result |
|---|---|
| detected 0.3 % off (`buck.cir`, `v(out)`, `--steady-tol 0.01`) | E0360 with a warning that names the source |
| two clocks 0.05 % apart | error with the same warning |
| 10 us signal beside a 20 us clock | E0364: every column has to repeat; the 20 us signal gives 20 us |
| three times the period, through the API | solution, and a notice with the shorter period |
| `astable.cir`, no source | E0360 and a warning; with `--shoot-tol 1e-3` it converges and oscillates |
| solution at rest, through the API | E0368 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test shooting_auto` (C1 to C8) | 18 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test shooting` (030) | 27 passed; 0 failed, with TC-173-1 |
| `--test steady` (018), `--test progress`, `cli`, `docs_commands`, `test_pairs`, `usage_errors` | 0 failed |
| `cargo test --release -p lohuwika-core --lib --test shooting --test stepwise` | 173, 5 and 18 passed; 0 failed |
| doc tests of `find_period`, `shoot`, `PatternReport` | passed |
| `--shoot <number>`, 6 runs, binary of the base against the new one: CSV and messages | 0 differ |
| 68 netlists without `--shoot`, the same comparison (33 exit 0) | 0 differ, 1 more left out (over 30 s) |
| clippy, whole workspace | clean |
| together with 200 (trial merge): `shooting_auto`, `shooting_jobs`, `test_pairs` | 18, 7 and 3 passed; 0 failed |
| full local run after the merge of `dev` | 3264 passed 0 failed 17 ignored (batch of 281 298 013 173 304) |

C3: largest difference of `x0` is 0.44 of `shoot-tol` for `buck.cir`.

## Test changes

TC-173-1: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md), `--shoot auto` without `--steady` is E0361 as the ticket asks.

## Not verified, open points

- The start is another one than with `--shoot <period>`, so the time steps differ. `x0` is the same only to about
  `shoot-tol`: `steady/pwm_rc.cir` differs by 1.05 of it. C3 asks for `buck.cir` only.
- `auto` saves no start-up time: the search is a normal run on the slower general solver.
- Found in 030, not changed here: with `--shoot <period>` the current of a voltage source can be wrong in the first row
  (t = 0). `steady/pwm_rc.cir`, `--shoot 5e-5`: `i(vp)` is 1.86e-4 A instead of 9.13e-4 A. States and later rows are right.
- Windows was not run here.
