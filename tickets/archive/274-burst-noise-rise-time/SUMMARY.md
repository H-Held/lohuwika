# 274 - Summary

- Result: burst noise has the given mean rate and mean duration also when many times are shorter than the edge. A
  rise time that is not shorter than `duration` or than the mean gap is refused with E0211. Docs:
  [SPEC section 12](../../../library/SPEC.md#12-noise-and-interference-sources),
  [library.md](../../../docs/api/library.md#noise-sources).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/274-burst-noise-rise-time/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the next bursts or gaps give back what a short one gets more | right means wherever they are possible, and a longer run still only continues the series |
| 2026-12-23 | `rise_time` not shorter than `duration` or `1 / rate - duration`: E0211 | every burst reaches `amplitude` (SPEC), so no series has these means |
| 2026-12-23 | "right before" (R2): no time was shorter than the edge. Such a series keeps every bit, another one up to its first longer time | the other ones had a wrong mean |
| 2026-12-23 | default of `rise_time` in the format also at most half of the mean gap | else a short gap is refused without a given `rise_time` |
| 2026-12-23 | the shipped part keeps its default of 1 us | `duration=0.2u` alone is now an error that names `rise_time` |

Rejected: a shorter mean of the random times (changes the bits of every series); lower peaks (SPEC: switches between
0 and `amplitude`); refuse every series with a short time (depends on seed and stop time).

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core --lib noise` (C3 and the means) | 11 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test noise_sources` (C1 to C3) | 13 passed; 0 failed |
| without the fix | 2 tests in core and 3 in cli fail, as wanted; the test of the same bits passes with the old code too |
| fast tests of core, spice, libformat, libcheck, cli | 2073 passed; 1 failed: a mistake in the new helper `duty_and_rate`, which left out a burst that goes on at the end. After its correction `noise_sources`: 13 passed; 0 failed |
| `lohuwika-libcheck check --deny-warnings library/` | checked 43 files: 0 errors, 0 warnings |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2611 passed 0 failed 17 ignored (batch of 271 276 272 268 274) |

## Test changes

None.

## Not verified, open points

- With `rise_time` near `duration` the times are no longer exponentially distributed; only the means are promised.
- Windows only in CI.
