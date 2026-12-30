# 355 - Summary

- Result: every path of the list "Missing tests" of cleanup 329 has a test, or a reason why not. No test found a bug.
- Merged into: dev, in one batch (355, 356). Version impact: none.
- Last complete progress: `tickets/355-missing-tests-cleanup-329/PROGRESS.md` at commit `902cd8a7` (table: which test for which path).

## Decisions

| When | What and why |
|---|---|
| 2026-12-30 | Doc comment of `Imported.nets` corrected: it promised an order by name that the code never had. No behaviour change |
| 2026-12-30 | `docs/api/pole-zero.md` lists the two messages that were missing |

## Paths without a test

| Path | Reason |
|---|---|
| "a period could not be simulated from its start" | the solver with the cache refuses circuits with memory before; left is a solver failure in a period that the run just solved |
| `MOST_DROPS`, E0902 | the ticket allows a reason: hard to reach, defensive |
| `linexact`, "pin or load drivers" | a driver is refused one check earlier |
| NaN in the range check of a curve | the solver refuses NaN before; that is tested |
| unit per sheet instance (242-5) | needs a reference netlist of a real KiCad, see below |

## Tests

| Command | Result |
|---|---|
| all tests of the workspace, release build, at `861f9111` (batch 355, 356; Linux, local) | 4265 passed; 4 failed; 26 ignored. The 4 are browser tests of `lohuwika-layout --test field`: no Chromium on this computer, they pass in CI |
| CI 52787944117 at `861f9111` | Linux, Windows, cargo deny: success |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |

## Test changes

None. Only new tests.

## Not verified, open points

- 242-5: one sheet used twice with other units, against a netlist of a real KiCad. No KiCad on this computer.
