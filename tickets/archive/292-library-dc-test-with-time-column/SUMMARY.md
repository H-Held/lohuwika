# 292 - Summary

- Result: `lohuwika-libcheck check` and `lohuwika library-test` refuse a measurement file whose first column does not fit
  the analysis (E0273). For `dc` the first column is the swept value in V or A, for `tran` the time.
  Docs: [SPEC.md](../../../library/SPEC.md#14-reference-tests), sections 14 and 19.
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/292-library-dc-test-with-time-column/PROGRESS.md` on the ticket branch, the commit
  before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | E0273, no new code | it is the code of all header problems |
| 2026-12-23 | `dc` takes `v[mV]`, `i[A]` and so on, any name, converted | C2; before, no correct file was possible for `dc` |
| 2026-12-23 | `time[us]` is a time column, also for `.stim` | C2; same reader |
| 2026-12-23 | data files (units in the second line) keep their behaviour, documented | a check could refuse old libraries |
| 2026-12-23 | new in the crate: `measurement::parse_axis`, `measurement::Axis` | `parse` stays as it was |

## Tests

| Command | Result (summary line) |
|---|---|
| C1 `check`: `another_axis_is_e0273` before the fix | failed: `checked 1 file: 0 errors, 0 warnings`, exit code 0 |
| C1 `library-test`: `measurement_with_another_axis` before the fix | failed: `PASS generic_test_bench sweep`, exit code 0 |
| C2: `axis_of_the_analysis`, `measurement_with_the_axis_of_the_analysis` before the fix | failed: `the first column must be time[s] or time[ms]` |
| `lohuwika-libformat`, `-libcheck`, `-spice`, `-cli` without medium and slow tests | 1905 passed; 1 failed; 6 ignored. The failure was a mistake in the new test itself (it renamed two columns); after its correction `--test library_parts`: 41 passed; 0 failed |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 3189 passed 0 failed 17 ignored (batch of 296 291 292 231 232) |

## Test changes

None.

## Not verified, open points

- A data file with the units in the second line has the same gap: `time` in `s` for a `dc` test is not refused.
- Medium and slow tests were not run here.
