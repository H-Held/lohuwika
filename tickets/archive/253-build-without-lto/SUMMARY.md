# 253 - Summary

- Result: the release build has `lto = "off"`. Four test programs of `lohuwika-cli` build in 2 s instead
  of 105 s; speed and output of the program are the same.
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/253-build-without-lto/PROGRESS.md` on the ticket branch, the commit
  before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `off` for all release builds, no extra profile for tests | a second profile brings no speed and would let the tests check another program than the user gets |
| 2026-12-23 | the CI time limit stays 60 minutes | `.github/` is protected, and the limit is no problem any more |

## Measurements

i7-9850H, median of 5 runs in turns, seconds of `off` divided by seconds of `fat`:

| What | Result |
|---|---|
| 25 long suite50 netlists, `--record none` | median 0.996, 0.978 to 1.014; `timer_l2` 1.109, repeated with 9 runs 1.004 |
| 3 netlists with CSV output | 1.000 to 1.012 |
| build of 4 test programs, `fat` / `thin` / `off` (one run) | 105 s / 117 s / 2 s |
| size of the program | 56.5 MB instead of 52.9 MB |

## Tests

| Command | Result (summary line) |
|---|---|
| suite50 `same`, `off` against `fat` (C3) | same: 50 of 50 equal |
| tests of the suite50 tool (C4) | 15 passed; 0 failed |
| full local run, without 4 browser tests (no Chromium here, CI runs them) | 2131 passed 0 failed 16 ignored (batch of 253) |

The measured program was the state of ticket 198, the same setting for both builds.

## Test changes

- none

## Open points

- Two Linux CI runs of 2026-12-22 failed in the step `Test` (`1ccbb58`, `1052372`). The log needs a login. The
  same code passed in five other runs and in all local runs. Not explained.
