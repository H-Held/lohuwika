# 274 - Progress

Updated: 2026-12-23 04:10 UTC

## State

Code, tests and docs are ready. The full run is open.

## Next step

Full run, review, merge.

## Decisions and assumptions

- 2026-12-23: both ways of R1 are used. A series is made wherever the means are possible, only the rest is refused.
- 2026-12-23: a burst or gap shorter than the edge still gets the length of the edge. The next bursts, or the next
  gaps, give that time back. So the sum of the times is the one of the plain series, and the means stay. A longer run
  still only continues the series.
- 2026-12-23: refused with E0211 when `rise_time` is not shorter than `duration`, or not shorter than the mean gap
  `1 / rate - duration`. Every burst reaches `amplitude`, so no burst is shorter than an edge at half of the height.
  With equal values only a strictly periodic signal is possible, which is no random noise: also refused.
- 2026-12-23: no lower peaks. SPEC section 12 says that the source switches between 0 and `amplitude`.
- 2026-12-23: R2, "right before" means: no time of the series was shorter than the edge. Such a series keeps every
  bit. Another series keeps its bits up to the first time that was made longer.
- 2026-12-23: the default of `rise_time` in the format is now also at most half of the mean gap. Without this, a short
  gap would be refused although the user gave no `rise_time`. Other defaults stay.
- 2026-12-23: the shipped part keeps its default of 1 us. `duration=0.2u` needs a `rise_time`, and the error says so.
- 2026-12-23: with `rise_time` near `duration` the times are no longer exponentially distributed. Only the means are
  promised. SPEC section 12 says how the times change.

## Rejected approaches

- A shorter mean of the random times that makes up for the edge: it changes the bits of every series.
- Refuse every series with a time shorter than the edge: this depends on the seed and the stop time.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core --lib noise` | 11 passed; 0 failed |
| the same without the fix | `a_long_edge_keeps_the_mean_rate_and_length`, `an_edge_longer_than_the_mean_times_is_refused` FAILED, as wanted; `long_times_keep_their_bits` passes with the old code too |
| `cargo test --release -p lohuwika-cli --test noise_sources` without the fix | the 3 new tests FAILED, as wanted |
| fast tests of `lohuwika-core`, `-spice`, `-libformat`, `-libcheck`, `-cli` | 2073 passed; 1 failed: a mistake in the new helper `duty_and_rate`, which left out a burst that goes on at the end. After its correction `noise_sources`: 13 passed; 0 failed |
| `lohuwika-libcheck check --deny-warnings library/` | checked 43 files: 0 errors, 0 warnings |
| `cargo clippy -q --workspace --all-targets -- -D warnings` | clean |

## Test changes

None.

## Open problems

None.
