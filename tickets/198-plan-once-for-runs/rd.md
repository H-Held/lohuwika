# 198 - Plan once for all runs of `.step`, `--mc`, `--wc`

- Status: in-progress
- Difficulty: hard (plan reuse with other values)
- Task: none
- Requested by: Dennis (2026-12-18, performance order: resources, recording, parallel runs)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/198-plan-once-for-runs
- Merge into: dev
- Needs: none
- Related: 008, 062, 063, 192
- Decision: none
- Version impact: Z

## Goal

Runs of a sweep or Monte Carlo have the same structure, only values differ (findings of
062 and 063). Today every run imports, plans and compiles again. Planning once and
reusing the plan saves this time for every run.

## Requirements

- R1: With `.step` over element values and with `--mc`/`--wc`, import and plan (sparsity, ordering, compiled solver) are done once; runs only set values.
- R2: Output byte-identical to today for every `--jobs` (062 C5, 063 C2).
- R3: 1000 runs of a short circuit (`--mc 1000`, suite50 short netlists): at least 1.3 times faster than today, median of 7 (assumed goal).
- R4: A step that changes the structure (a parameter in a subcircuit choice, a value 0 that removes an element) falls back to a full build for that run.

## Edge cases and errors

- A run whose values make the plan invalid: full build, same output, no error.

## Affected areas

- `crates/lohuwika-spice/src/import`, `crates/lohuwika-core` (plan with new values), `crates/lohuwika-cli/src/step_cmd.rs`.

## Out of scope

- AVX2 lanes for four runs (063 findings).

## Decisions and assumptions

- 2026-12-18: goal 1.3 assumed, to be measured first.
