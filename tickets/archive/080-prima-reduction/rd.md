# 080 - Model order reduction (PRIMA) for PEEC board networks

- Status: done
- Difficulty: expert (Krylov subspace, passivity, large sparse systems)
- Task: none
- Requested by: Henry
- Locked by: none
- Base: dev
- Branch: ticket/080-prima
- Merge into: dev
- Needs: 049 (PEEC RLC network of a board on `dev`)
- Related: 047 (EMC), 079, 081
- Decision: [open](../../../decisions/open/2027-01-01-080-peec-ports-on-nets.md), does not block
- Version impact: Y

## Goal

A PEEC model of a board has thousands of R, L, C (and mutual L). Reduced
to a small passive model it can run inside a transient circuit simulation.

## Requirements

- R1: `lohuwika layout peec <board> --reduce <order> --ports <list> [--fmax <hz>] -o <model.cir>`:
  PRIMA (block Arnoldi, congruence transform) of the PEEC network to `order`
  states, ports = named pads/nets.
- R2: Result is passive by construction; written as subcircuit (state-space
  stamps or RLC network) usable in `lohuwika run`.
- R3: Report: original and reduced size, max error of port impedance up to
  `--fmax` (default 1 GHz) in dB, run time.
- R4: Reduced model in transient gives same port voltages as the full PEEC
  network within the reported error.

## Edge cases and errors

- Order ≥ original size: `error E1140: --reduce <k> not below network size <n>`, exit 2.
- Port not found: `error E1141: port '<p>' not found on board`, exit 1.
- Krylov breakdown (deflation fails): `error E1142: reduction failed at order <k>: <reason>`, exit 1.

## Affected areas

- `crates/lohuwika-layout/` (PEEC export), `crates/lohuwika-math/` (Arnoldi), CLI, docs, `CHANGELOG.md`.

## Out of scope

- Non-linear parts in the board model.

## Decisions and assumptions

- 2026-12-09: Release: later (Henry). Error range E1140–E1149 (assumed).
- 2026-12-21: C4: a non-congruent projection does not surely give Re(Z) < 0, so the check could not fail reliably; now a known non-passive model.
