# 327 - Summary

- Result: `.loop` gives the right margins also with few points of `.ac`: it calculates more points between them. `.noise` treats a
  gain that is only rounding as 0, with the notice that exists for 0.
- Merged into: dev, in one batch with 323, 324, 326, 113. Version impact: Z.
- Last complete progress: `tickets/327-loop-and-noise-doubtful-values/PROGRESS.md` at commit `57f90823`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | More points instead of a warning: at least 10 per decade, up to 8 halvings where the phase turns by more than 90 degrees | R1 allows both; the right value is better. The CSV keeps the points of `.ac` |
| 2026-12-23 | At most 8 halvings | a long delay turns the phase many times between two points; the run would take long |
| 2026-12-23 | An extra point without a solution is left out | only the points of `.ac` had to have a solution before |
| 2026-12-23 | The gain of `.noise` is refined; one that still changes by more than half after 3 steps is 0 | rounding shrinks by many decades per step, a real gain stays, also far below -200 dB |
| 2026-12-23 | A gain below 1e-14 of the terms of its sum is 0 | the old limit, now also for the equations behind the output voltages |

## Rejected approaches

- Only a bound from the size of the terms for the noise gain: in B8 all terms are rounding themselves, the bound is too small.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `ce7f4931` (batch of 323, 324, 326, 327, 113 on `dev` with 342; Linux, local) | 3973 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52721443904 at `ce7f4931` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |
| `--test loop_gain --test noise_analysis -- t327` with the old `ac.rs`, `noise.rs`, `loop_gain.rs` | 3 of 5 fail: C1, sharp resonance, C3. C2 and C4 pass, as they must |
| `.loop` with 1 ms delay, `.ac dec 10 1 10Meg`, old and new | phase margin -331.616 deg before, -1051.62 deg now; `dec 200` gives -1051.62 deg |

## Test changes

None, only new tests.

## Not verified, open points

- A phase that turns by about 360 degrees or more within a tenth of a decade (long delay) can still be followed wrongly,
  mostly for the gain margin. `loop-gain.md` says so.
