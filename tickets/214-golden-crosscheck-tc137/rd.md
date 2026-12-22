# 214 - Independent cross-check of the 4 golden cases of TC-137-1

- Status: in-progress
- Difficulty: hard (switch events, two engines, tolerance derivation)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/214-golden-crosscheck
- Merge into: dev
- Needs: none
- Related: 137 (archived, TC-137-1), 213, 082
- Decision: Henry, 2026-12-21 (first oracle data in protected folders of 213)
- Version impact: none

## Goal

Golden cases `models_switch`, `models_gate_driver_load`,
`models_gate_driver_gate`, `models_switch_timing_fixed` have reference files
from the Rust engine itself (TC-137-1). They test nothing independent. Add a
second reference: analytic where possible, else ngspice once offline.

## Requirements

- R1: `engine-golden/crosscheck/README.md`: per case "analytic" or "ngspice"
  with reason.
- R2: Analytic cases: closed formula per switch phase (RC/RL charge and
  discharge between events), derivation in `engine-golden/crosscheck/`.
- R3: ngspice cases: netlist, exact command, ngspice version and output CSV in
  `engine-golden/crosscheck/`. CI does not need ngspice.
- R4: `crates/lohuwika-core/tests/golden_crosscheck.rs` compares the Rust
  result with R2/R3. Tolerance from the step-size rule (082 or `tests/oracle/`),
  written in README with formula. Fast class.
- R5: Mismatch above tolerance: no change of golden data, tolerance or engine.
  New file in `decisions/open/` with case, time, want, got, limit. Test stays
  `#[ignore = "decision <file>"]`, recorded as test change.
- R6: Failure line: `CROSSCHECK: <case>: t=<s>, want=<x>, got=<y>,
  limit=<z>`.

## Edge cases and errors

- Switch event time differs between ngspice and LoHuWiKa by < 1 step:
  compare values from 2 max-steps after each event on; event time compared
  separately within 1 max-step (assumed).

## Affected areas

- `engine-golden/crosscheck/` (new), `crates/lohuwika-core/tests/golden_crosscheck.rs` (new)

## Out of scope

- `engine-golden/cases/*.csv` stay unchanged. Other golden cases.

## Decisions and assumptions

- 2026-12-21: analytic where possible, else ngspice offline (Henry).
- 2026-12-21: event window rule above (assumed); changes need Henry's decision.
