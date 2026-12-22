# 089 - Layout `--compare`: same value is `same`; numbers in every list and nested list compared; `--detail summary` cuts nested lists

- Status: in-progress
- Difficulty: medium (compare walk, rounding, summary walk)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bug found by 084)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/089-layout-compare-precision-lists
- Merge into: dev
- Needs: none
- Related: 084 (findings L1 to L3), 032, 036, 046
- Decision: none
- Version impact: Y

## Goal

Three gaps in the baseline compare and summary of `lohuwika layout`
(`crates/lohuwika-layout/src/lib.rs`), found in cleanup 084:

1. The baseline holds numbers rounded to 4 decimals, `now` is compared at
   full precision. An unchanged board gives e.g.
   `conservation_error_ppb: {baseline 0.0001, now 0.0001, delta_percent -36.6, trend "better"}`.
   Values below 0.00005 are 0 in the baseline: `delta_percent` null, trend
   not `same`.
2. Lists whose entries have no `name`/`ref`/`item` are copied as they are
   (`other => other.clone()` in `compare_at`): numbers in
   `hotspots.density`, `hotspots.vias`, `hotspots.necks` of `field` get no
   `{baseline, now, ...}` (docs/api/layout.md: "`--compare` replaces every
   number in `results`").
3. `--detail summary` only cuts lists directly under `results`;
   `hotspots.vias` of `field` is not cut (docs: "every list in `results`").

## Requirements

- R1: `--save-baseline`, then `--compare` on the same unchanged board:
  every compared value has trend `same` and `delta` 0, for `info`, `dc` and
  `field`.
- R2: Every number in `results`, also inside lists without a key field and
  inside nested objects, is replaced by `{baseline, now, delta,
  delta_percent, trend}`. Entries of keyless lists pair by position
  (assumed).
- R3: `--detail summary` keeps the first 10 entries of every list in
  `results`, at any depth, and sets `truncated` when any list was cut.

## Edge cases and errors

- Baseline 0 and now 0: `same`. Baseline 0, now not 0: `delta_percent` null
  as today, trend by direction.
- Keyless list of other length than in the baseline: extra entries `new` or
  `gone` (assumed).

## Affected areas

- `crates/lohuwika-layout/src/lib.rs` (`compared`, `compare_at`, summary cut), tests in `crates/lohuwika-layout/tests/`, `docs/api/layout.md` (pairing rule).

## Out of scope

- JSON format of a compared value, codes, other tools.

## Decisions and assumptions

- 2026-12-09: found by review in 084; item 1 reproduced with `strip.kicad_pcb` and `dc`.
