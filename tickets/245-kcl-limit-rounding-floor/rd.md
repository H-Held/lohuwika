# 245 - KCL invariant limit below the rounding floor

- Status: in-progress
- Difficulty: medium (rounding analysis, small test change)
- Task: none
- Requested by: dennisclaude1 (found by 211)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/245-kcl-limit-rounding-floor
- Merge into: dev
- Needs: none
- Related: 211
- Decision: [2026-12-22-245-kcl-limit](../../decisions/closed/2026-12-22-245-kcl-limit.md)
- Version impact: none

## Goal

`kcl_diode_bridge` and `kcl_ideal_switch` (211 R2) run again without `#[ignore]`.

## Evidence

Limit of 211 R2: `|Σ i| ≤ 1e-9 · Σ |i| + 1e-15 A`. Release build, Linux:

- `KCL: ideal_switch: t=1.2015000001599997e-3, node=c1(device), value=-1.1638800167992208e-8, limit=2.5916679193177462e-12`.
  First step after the switch event, h = 1e-14 s. Capacitor conductance C/h = 1e8 S,
  v = 2.59 V: eps · C/h · v = 5.8e-8 A.
- `KCL: diode_bridge: t=7.284273784325834e-3, node=0, value=2.900092470287061e-14, limit=1.0027136820557045e-15`.
  h = 4.8e-7 s: eps · 2C/h · v = 6.7e-14 A. The current to ground is only 1.4e-9 A, so the
  relative part of the limit does not help. 25 of 926 time points over the limit.

The worst residuals are 0.2 to 2.4 times eps · G · v (G = largest conductance at the node): double
rounding, no missing stamp. Tellegen (R1) passes in both circuits.

## Requirements

- R1: Limit of 211 R2 as decided.
- R2: Both tests run without `#[ignore]` and pass.
- R3: `kcl_detects_flipped_current` still finds the corrupted current, also in
  `diode_bridge` and `ideal_switch`.
- R4: `tests/oracle/limits.txt`, `tests/oracle/README.md`, `docs/TESTING.md` (limit, number of
  ignored tests) updated.

## Edge cases and errors

- Step after a switch event (h = 1e-14 s): limit holds, a flipped current is still found.

## Affected areas

- `crates/lohuwika-core/tests/` (`invariants.rs`, `support/invariant.rs`, `oracle/`)
- `docs/TESTING.md`

## Out of scope

- No engine change, except with option C of the decision.

## Decisions and assumptions

- 2026-12-30: decision A (Henry), with `G · v` as the largest value of the whole circuit: `diode_bridge` fails with the value per node.
