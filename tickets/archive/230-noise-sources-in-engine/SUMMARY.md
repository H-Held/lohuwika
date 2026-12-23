# 230 - Summary

- Result: parts of kind `noise_source` (white, pink, burst, ripple, esd) run in the engine and in
  `library-test`. No `SKIP` lines for them any more. Docs:
  [library.md](../../../docs/api/library.md#noise-sources),
  [SPEC section 12](../../../library/SPEC.md#12-noise-and-interference-sources).
- Merged into: `dev`
- Version impact: Y

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | module `lohuwika_core::noise`; `Random` (SplitMix64) moved there from the source function `telegraph` | one generator for this ticket, `telegraph` and 012; the series of `telegraph` keep their bits |
| 2026-12-23 | white and pink are made point by point with filters, not with one transform of the whole run | a longer run then only continues the series |
| 2026-12-23 | white: 4 points per period of the bandwidth, filter also corrects the straight lines between the points | density within 5 % up to 0.9 of the bandwidth |
| 2026-12-23 | pink: sum of low-pass filters, one per octave | 1/f inside of the band, half of the power at `f_min` and `f_max`; written into the SPEC |
| 2026-12-23 | at most 1000000 points (E0211) | the series is made before the run; same limit as `telegraph` |
| 2026-12-23 | esd: `rise_time` 10 % to 90 %, `decay_time` time constant; sawtooth falls in 0.1 % of the period; default `rise_time` of a burst 1 % of `duration`, at most 1 us (assumed) | the format did not say it |
| 2026-12-23 | E0232 comes from the engine, not from `lohuwika-libcheck` | `seed` is optional in the format; files without it stay valid |

## Tests

- 2430 passed 0 failed 16 ignored (batch of 156 197 198 230)
- `lib230_c10` to `lib230_c23` and 5 more in `noise_sources.rs`; 7 unit tests in `noise.rs` (density of white
  and pink noise, rate and length of bursts, limits).
- `library-test library/`: 53 passed, 0 failed, 4 parts skipped (state machines, 229).
- `lohuwika-libcheck check --deny-warnings library/`: 0 errors, 0 warnings.

## Test changes

- TC-230-1: two tests and one list expected noise sources to be skipped; now they must pass.

## Open points

- Two instances of one part give the same series. An own seed per instance needs a parameter in the format.
- `--mc` does not change the series.
- The esd pulse has the shape of the format (double exponential), not the exact one of IEC 61000-4-2; for that
  there is the source function `esd`.
- Last complete `PROGRESS.md`: see the branch before the merge.
