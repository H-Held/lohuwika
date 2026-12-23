# 079 - Vector fitting: rational models from frequency data

- Status: in-progress
- Difficulty: expert (iterative pole relocation, passivity, numerics)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/079-vector-fitting
- Merge into: dev
- Needs: 078 (Laplace source on `dev`, carries the result)
- Related: 013 (fit to measurements), 049 (PEEC impedance data), 080
- Decision: none
- Version impact: Y

## Goal

Measured or computed impedance/transfer curves (e.g. capacitor impedance
from datasheet, PEEC result, network analyser CSV) become a small model that
runs in transient.

## Requirements

- R1: `lohuwika fit rational <data.csv> --order <n> [-o model.cir]`: CSV
  `freq_hz,re,im` or `freq_hz,mag_db,phase_deg` (detected from header).
- R2: Vector fitting (Gustavsen/Semlyen) with relaxed pole relocation;
  stable poles enforced (flip to left half plane).
- R3: Output: subcircuit with one `laplace=` source (078) or RLC equivalent
  (`--form rlc`), plus fit report: RMS error in dB, max error, frequency of max error.
- R4: `--passive`: enforce passivity for impedance data (check real part ≥ 0
  on a dense grid, perturb residues); report says `passive: yes/no`.
- R5: Docs `docs/api/fit-rational.md` with method source.

## Edge cases and errors

- Fewer than 3·order points: `error E1130: fit: <n> points too few for order <k> (need <3k>)`, exit 1.
- Not converged after 50 iterations: result written, warning `fit did not converge; rms error <e> dB`.
- Non-increasing frequencies: `error E1131: <file> line <n>: frequency not increasing`, exit 1.

## Affected areas

- `crates/lohuwika-math/` (fit), `crates/lohuwika-cli/` (`fit rational`), docs, `CHANGELOG.md`.

## Out of scope

- Multi-port (S-parameter matrices) fitting (later).

## Decisions and assumptions

- 2026-12-09: Release: later (Henry). Error range E1130–E1139 (assumed).
