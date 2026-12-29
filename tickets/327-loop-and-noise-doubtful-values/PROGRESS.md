# 327 - Progress

Updated: 2026-12-29 23:00 UTC

## State

Code, tests and docs are done; all checks of `eval.md` pass.

- 2026-12-29: everything is committed and pushed. CI run 52628614816: Linux and `cargo deny` green. Windows: only the 5 tests of `lohuwika-mcp --test mcp_http` fail, as on `dev` (LoHuWiKa#342). Cargo stops there, so the crates after `lohuwika-mcp` did not run on Windows.

## Next step

Merge `dev`, full test run (all time classes), `SUMMARY.md`, merge into `dev`. Waits for LoHuWiKa#342: until then Windows CI is red.

## Decisions and assumptions

- 2026-12-23: `.loop` calculates more points between those of `.ac` instead of a warning: at least 10 per decade, and up to 8 halvings where the phase turns by more than 90 degrees: R1 allows both; the right value is better than a warning. No warning exists, so none can appear for ordinary sweeps. The CSV keeps the points of `.ac`.
- 2026-12-23: at most 8 halvings: a long delay turns the phase many times between two points; without a small limit the run would take long.
- 2026-12-23: an extra point without a solution is left out: only the points of `.ac` had to have a solution before.
- 2026-12-23: `.noise` refines the solution for the gain; a gain that still changes by more than half after 3 steps is 0: rounding of the factors gets smaller by many decades per step, a real gain stays, also far below -200 dB. A gain that settles in the first step keeps its bits.
- 2026-12-23: a gain below 1e-14 of the terms it is the sum of is 0 too: this is the old limit (output voltages only), now also for the equations behind them.

## Rejected approaches

- Only a bound from the size of the terms for the noise gain: in B8 all terms are rounding themselves, so the bound is too small.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-core -p lohuwika-cli`, fast tests and doc tests | 2196 passed; 0 failed |
| `--test loop_gain --test noise_analysis -- t327` with the old `ac.rs`, `noise.rs`, `loop_gain.rs` | 3 of 5 fail: few points (C1), sharp resonance, gain of rounding (C3). C2 and C4 pass, as they must |
| `.loop` with 1 ms delay, `.ac dec 10 1 10Meg`, old and new | phase margin -331.616 deg before, -1051.62 deg now; `dec 200` gives -1051.62 deg |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |

## Test changes

None, only new tests.

## Open problems

- A phase that turns by about 360 degrees or more within a tenth of a decade (long delay) can still be followed wrongly, mostly for the gain margin. `loop-gain.md` says so.
- 218 is committed on its branch now. It does not change `noise.rs` of the core or `noise_cmd.rs`; both tickets change `noise-analysis.md` and `tests/noise_analysis.rs`.
- Not run here: the full run, `speed_medium`, `speed_slow`, `cargo deny check`, Windows.
