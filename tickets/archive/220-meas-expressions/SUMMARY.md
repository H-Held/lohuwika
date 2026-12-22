# 220 - Summary

- Result: `.meas tran` takes an expression of signals in braces for `max min avg rms pp integ find`. New error E0530.
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `a5cc1c3`, `tickets/220-meas-expressions/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | E0530 only when the window uses the sample (its neighbours included) | `{1/v(a)}` with `from`/`to` in a good range must work |
| 2026-12-22 | E0530 gives no table; with `--mc`/`--wc` the run counts as undefined | one bad run must not stop a tolerance analysis |
| 2026-12-22 | unit `V`, `A`, `W`, `Ohm`, else `-`; `integ` adds `*s` | no wrong unit for sums of different units |
| 2026-12-22 | `x^y` is `\|x\|^y` | as in B sources |
| 2026-12-22 | an expression never gives `-0` | `f64::max(0, -0)` may be either: stream and table differed in a release build |
| 2026-12-22 | `trig`/`targ`, `duty`, `i_step`, `i_peak` keep plain signals | not in R1 |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --locked -p lohuwika-spice` | 240 passed; 0 failed |
| `cargo test --locked -p lohuwika-cli` (without the 4 browser tests) | 657 passed; 0 failed; 8 ignored |
| CI on `a5cc1c3` (full run: Linux, Windows, cargo deny) | pass |
| full local run after the merge of `dev` (release, no LTO, without the 4 browser tests, which CI runs) | 1893 passed 0 failed 16 ignored |

## Test changes

None. New tests only.

## Not verified, open points

None.
