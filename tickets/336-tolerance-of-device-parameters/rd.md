# 336 - Monte Carlo and worst case of library part parameters

- Status: in-progress
- Difficulty: hard (sampling of part parameters inside the step runner, same bits on every system, new `.tol` target form)
- Task: INT-09
- Requested by: LoHuWiKa#335 (Dennis's AI)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/336-tolerance-of-device-parameters
- Merge into: dev
- Needs: none
- Related: 335, 063
- Decision: none
- Version impact: Y

## Goal

`--mc` and `--wc` vary only R, C and L of the netlist (`.tol`, LoHuWiKa#063). Parameters of library
parts (a battery capacity, the length of an LED strip) have no tolerance runs. The project file of
LoHuWiKa#335 refuses `[tolerance] items = [{ param = "<device>.<parameter>", ... }]` with E1545.
After this ticket the user can vary them in Monte Carlo and worst-case runs.

## Requirements

- R1: `.tol X<inst>.<param> <percent> [dist=uniform|gauss]` varies a `real` parameter of a library
  instance in `--mc` and `--wc` runs, inside the declared `min`/`max` of the parameter.
- R2: `[tolerance] items = [{ param = "<device>.<parameter>", percent = <p> }]` of the project file
  (`docs/api/project.md`) gives that line; E1545 is gone for `real` parameters.
- R3: Same seed, same values on every system; the CSV of a run equals the netlist with the drawn
  value written by hand.
- R4: `integer`, `boolean`, `enum` parameters and parameters that are not `adjustable`: exact error
  code and text.

## Edge cases and errors

- Drawn value outside `min`/`max` of the parameter: clamped or refused; decide and document.
- Parameter given as `{expression}`: refused with its own code.

## Affected areas

- `crates/lohuwika-spice/src/netlist/tolerance.rs`, `crates/lohuwika-cli/src/step_cmd.rs`,
  `crates/lohuwika-cli/src/sidecar/mod.rs`, `docs/api/tolerance.md`, `docs/api/project.md`.

## Out of scope

- Correlated tolerances, tolerance of drives and stimuli.

## Decisions and assumptions

- 2026-12-26: split from LoHuWiKa#335 R7, which keeps E1545 for device parameters.
