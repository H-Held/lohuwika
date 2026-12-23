# 019 - Summary

- Result: `lohuwika run --progress=json` writes JSON lines about the running simulation on standard error:
  time, steps, rejected steps, Newton iterations, estimated remaining time and the state of `--steady`.
  `--progress-interval` sets the distance. The result stays the same, bit for bit.
  Docs: [PROGRESS_JSON.md](../../../docs/integration/PROGRESS_JSON.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/019-progress-json-patterns/PROGRESS.md` on the ticket branch, the commit
  before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | Other messages stay on standard error between the progress lines; a progress line is a JSON object with the key `event` | C1 asks for JSON in every line, C10 and C11 need the text messages; dropping them would lose warnings |
| 2026-12-23 | `done` is the very last line, also after `--timing` and the reports | R4 |
| 2026-12-23 | Extra fields `eta_quality`, `exit_code`; every line has the common fields | findings in the ticket; one shape is simpler to read |
| 2026-12-23 | Exit code 3 has `status` `ok` with `exit_code` 3 and its `code` | the run is complete, only a check failed |
| 2026-12-23 | `eta_s` from 1 % on as R2 and C7 say, marked `rough` below 20 % | the finding proposes 5 %, the requirement wins |
| 2026-12-23 | Error text in the form of the program, `lohuwika: error E0340: ...`, not `error[E0340]: ...` | all codes of `run` look like this, as in 018 |
| 2026-12-23 | Counters contain the steps of attempts given up (fast level, general solver), `t` keeps its largest value | R3: nothing gets smaller |
| 2026-12-23 | `--cosim`, `--power` and stored results write `start` and `done` only | the stepwise engine has no receiver of rows; pieces would change the steps |
| 2026-12-23 | Usage error with `.step`, `--mc`, `--wc` | sweeps are out of scope, `--live` exists |
| 2026-12-23 | `--progress-interval` without `--progress` is a usage error | as `--events` without `--cosim` |
| 2026-12-23 | Hook: `RowSink::step` after each row; the solver only hands over three counters it has | small change in both loops, 229 works there |
| 2026-12-23 | The clock is read at most every 256 steps when steps are fast | cost |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core -p lohuwika-cli -p lohuwika-cosim -- --skip speed_medium --skip speed_slow` | 1526 passed; 0 failed; 6 ignored |
| `cargo test --release -p lohuwika-spice -p lohuwika-libcheck -- --skip speed_medium --skip speed_slow` | 461 passed; 0 failed; 2 ignored |
| `cargo test --release -p lohuwika-cli --test progress speed_medium` (C7; 2.2 to 3.0 s, so class medium) | 1 passed; 0 failed |
| C16: `--test progress -- --ignored`, median of 5, load 6 to 9 from other builds | -4.4 %, -3.7 %, -4.8 %; two earlier runs +0.6 %, +1.005 % (this one failed the 1 % limit) |
| C16: user time, one core, median of 41, RC ladder with 100 sections, 200 004 steps | without 0.570 s, with 0.575 s (+0.9 %); old program 0.564 s. Old against new without the option differs as much: noise |
| C16: the added work alone, 200 000 calls | 1.5 ms, about 0.3 % of the run |
| C17: also `2>&-` in the shell | exit code 0, CSV equal to the one of the old program |
| `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2577 passed 0 failed 17 ignored (batch of 099 019 229 266 275) |

## Test changes

None. One new test is `#[ignore]`: the benchmark of C16, it needs a quiet machine.

## Not verified, open points

- C16 was measured on a loaded machine only: the noise is larger than the limit of 1 %.
- Windows was not tried; the closed pipe (C17) runs there in CI.
- C7 first failed in the Linux CI: the run took 0.68 s there, an estimate needs 1 s. The test (new in this ticket)
  now makes the run longer until it takes 1.5 s; its checks are the same.
- lohuwika-studio does not read the lines yet. The field names wait for its check.
- After an error `patterns` is as in the line before, not of the last step.
- No lines during a long search for the operating point.
- The cache fields get values with 031.
