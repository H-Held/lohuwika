# 171 - Classic SPICE device bypassing in Newton iterations

- Status: ready
- Difficulty: medium (well-localized to `transient.rs`, `settings.rs`, and `SimResult`, requires careful convergence guard)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/171-device-bypassing
- Merge into: dev
- Needs: none
- Related: 162 (compiled solver), 164 (fast mode)
- Decision: none
- Version impact: Y

## Goal

Skip redundant nonlinear device evaluations (`exp`, MOS, BJT) during Newton iterations when a device's terminal voltages have barely changed since the previous iteration. This reduces per-iteration CPU cost on large circuits with many idle or slowly varying semiconductors while preserving accuracy within solver tolerances.

## Requirements

- R1: Add `pub bypass: bool` (default `false`) to `Settings` in `crates/lohuwika-core/src/sim/circuit/settings.rs`. When `false`, solver behavior and output are bit-identical to the current implementation.
- R2: Add `pub device_bypasses: u64` (default `0`) to `SimResult` in `crates/lohuwika-core/src/sim/circuit/mod.rs`. When `Settings::bypass` is `false`, `device_bypasses` is always `0`.
- R3: When `Settings::bypass` is `true`, `Engine::step_with` in `crates/lohuwika-core/src/sim/circuit/transient.rs` caches the stamped linearized MNA contributions of nonlinear semiconductor devices (`Kind::D`, `Kind::Nmos`, `Kind::Pmos`, `Kind::Npn`, `Kind::Pnp`) from the previous Newton iteration. On Newton iterations `it >= 1`, if all terminal voltages of a device changed by at most `abs_tol + rel_tol * max(|v_old|, |v_new|)` compared to the iteration where it was last evaluated, reuse the cached stamp instead of re-evaluating the device model and increment `SimResult::device_bypasses`.
- R4: Never bypass a device on the first Newton iteration of a step (`it == 0`), during `operating_point` / `frozen` pseudo-transient solves, or when `state.restart` is `true`. An iteration that bypassed a device never accepts the step: if it converges, run one more iteration with every device evaluated and accept only if that one converges too.
- R5: Add unit tests in `crates/lohuwika-core/src/sim/circuit/transient.rs` verifying bit-identical output when `bypass == false`, `device_bypasses > 0` with accurate waveforms on a multi-device circuit when `bypass == true`, and no bypass on large terminal voltage steps.

## Findings

- Adaptive trapezoid runs use the compiled solver (162, `compiled/run.rs`), which does not call `step_with`.
  Bypassing acts only on the general solver (`--fixed-step`, Gear, `Settings::compiled = false`).
- The speed gain is not measured.

## Edge cases and errors

- `bypass == false` (default): zero overhead, `device_bypasses == 0`, all existing golden tests remain bit-identical.
- Device terminal voltage jumps sharply between Newton iterations (e.g. diode turn-on or MOSFET switching): terminal delta exceeds `abs_tol + rel_tol * max(|v_old|, |v_new|)`, so the device is re-evaluated normally and not bypassed.
- `reuse_jacobian == true` combined with `bypass == true`: cached device stamps still populate `mna.rhs` cleanly on every Newton iteration while `mna.a` is cleared and re-stamped as required.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/settings.rs` – add `bypass: bool` (default `false`).
- `crates/lohuwika-core/src/sim/circuit/mod.rs` – add `device_bypasses: u64` to `SimResult`.
- `crates/lohuwika-core/src/sim/circuit/transient.rs` – per-device cached stamp buffer in `StepBuffers`/`Engine`, bypass check in `step_with`, and unit tests.

## Out of scope

- Linear devices (`R`, `C`, `L`, `V`, `I`), switches (`Sw`), and arbitrary `Kind::B` behavioural expressions.
- Subcircuit-level latency / event-driven bypassing across timesteps.
- Changing the default of `Settings::bypass` to `true` (kept `false` to preserve bit-identical golden baselines).

## Decisions and assumptions

- 2026-12-17: `Settings::bypass` defaults to `false` (assumed) so existing golden tests remain bit-identical until explicitly enabled or wired into a fast-mode preset (`164`).
- 2026-12-17: Scope limited to semiconductor devices (`D`, `Nmos`, `Pmos`, `Npn`, `Pnp`) because their `exp`/MOS/BJT evaluations dominate per-device nonlinear cost and depend solely on terminal node voltages (assumed).
- 2026-12-21: R4 named a "step residual" that the code does not have (only update norms); replaced by one unbypassed iteration.
- 2026-12-21: scope stays the general solver; extending to the compiled solver is not part of this ticket (assumed).
- 2026-12-21: netlist runs use the compiled solver (`import/directives.rs`: `s.compiled = true`), so this ticket gives them no speed-up. Low value; build last or drop (decision Henry).
