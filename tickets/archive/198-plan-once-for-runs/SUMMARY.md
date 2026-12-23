# 198 - Summary

- Result: runs of `.step`, `--mc`, `--wc` that differ only in values of R, C and L share one import
  per job and one plan of the solver. Same bytes. Docs:
  [step.md](../../../docs/api/step.md#import-and-plan).
- Merged into: dev
- Version impact: Y (new public functions; the ticket said Z)
- Last complete progress: `tickets/198-plan-once-for-runs/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | each run computes its pivot order and compares it; the plan is used again only for the same order | the order depends on the values; another order changes the last digits (R2) |
| 2026-12-23 | one import per job, not one for all | a circuit with formulas cannot be shared between threads; an import costs 0.07 to 0.25 ms |
| 2026-12-23 | `.step`: the netlist is flattened for each step and compared with the one before | a parameter can be anywhere; only this finds every other change (R4) |
| 2026-12-23 | merged although R3 is not met | see below; the goal was marked as assumed |

## R3: speed (C2 not met)

`--mc 1000 --record none --jobs 6`, i7-9850H, median of 7 runs in turns, 25 short suite50 netlists:
**median 1.12**, 0.92 to 1.44. `cmos_s2` with 0.92 gave 0.93 and 1.11 when repeated.

The goal of 1.3 is out of reach: time per run is 1.6 to 29 ms, import and plan are 10 to 50 % of it.
Without any import and plan the median factor would be about 1.2. Parts of a plan before this ticket:
machine code 0.22 to 0.33 ms, operations 0.03 to 0.60 ms, both saved; pivot order 0.01 to 0.28 ms and
equations 0.02 to 0.17 ms stay.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --lib --test reuse_plan --test step --test tolerance` (C1, C3 to C7) | 84, 3, 12, 11 passed; 0 failed |
| `--mc 40` of 25 short netlists, `--jobs` 1 and 5, output and messages against the base | 50 of 50 equal |
| suite50 `same` against the base | same: 50 of 50 equal |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2430 passed 0 failed 16 ignored (batch of 156 197 198 230) |

## Test changes

- TC-198-1: the unit test `unwritten_rows_give_a_message` fills the new field `reuse`. It is in the
  commit of the code, because the test does not compile without the field.

## Open points

- A step that changes a source or a model value is imported again, although the structure stays.
