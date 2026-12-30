# 363 - Wave propagation: 3D full-wave field solver (FDTD)

- Status: draft
- Difficulty: expert (new solver, long runs, GPU optional)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/363-full-wave-fdtd
- Merge into: dev
- Needs: decision on scope and source
- Related: 047, 049, 361
- Decision: none
- Version impact: Y

## Goal

PEEC and the formulas of 361 are quasi-static: right while the board is small against the wavelength. Antennas,
resonances of planes and radiation from about 1 GHz need Maxwell's equations.

## Starting point

Henry's `radar-emv` (Rust) has a working FDTD with layers, far field and optional GPU, used for a radar board
at 2.4 and 60 GHz. It could become a crate `lohuwika-field` instead of a new solver.

## Requirements (draft)

- R1: `lohuwika layout wave <board> --config <file>`: S-parameters between named ports over a frequency range.
- R2: Losses of copper and dielectric, absorbing boundary, graded mesh.
- R3: Microstrip line, patch antenna and plane resonance agree with published reference values. Limits are set
  before the first run.
- R4: Result as Touchstone file; use in `.tran` through a fitted passive model (later ticket).
- R5: Memory and run time are estimated before the run; above a limit the run does not start.

## Open questions for Henry

- Take over `radar-emv` (who holds the rights, licence as LoHuWiKa) or write new?
- Part of LoHuWiKa or an own repository? `docs/PRODUCT_PLAN.md` does not name a full-wave solver.
- Needed now, or after 360 to 362? Recommendation: after them, they change more simulations for less work.

## Edge cases and errors

- To be written when the questions are answered.
