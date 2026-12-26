# 049 - PEEC: high-frequency current distribution on the board (R + jωL)

- Status: in-progress
- Difficulty: expert (partial inductances, dense complex solve, size limits, validation)
- Task: INT-04 (field part; export to the engine later with ENG-08)
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/049-peec-hf-current
- Merge into: dev
- Needs: LoHuWiKa#036 (done): DC current solver (grid, conductivity, ports) in `lohuwika-layout`
- Related: LoHuWiKa#047 (viewer HF mode), LoHuWiKa#046, INT-03, INT-08, ENG-08
- Decision: none
- Version impact: Y

## Goal

At DC current takes the path of least resistance (036). At high frequency the
return current runs under the signal trace (least inductance). This ticket
computes that distribution per frequency, as base for the EMC view (047).

## Requirements

- R1: Copper of 032/036 split into rectangular segments (same grid or
  coarser, config `peec_grid_mm`, default 0.5 mm). Partial self and mutual
  inductances with closed formulas (Grover / Ruehli), across layers. Resistance
  per segment as in 036.
- R2: Solve `(R + jωL)·I = V` per frequency with the ports of 036 (sources,
  sinks). Output per frequency: complex current per segment, |J| and phase
  per cell, current per port. Same file format as 036 plus `freq_hz`.
- R3: Command `lohuwika layout hf <board> --config <file> --freq <list>`.
  Frequencies in Hz, list or `log:<from>:<to>:<per_decade>`.
- R4: Accuracy: self inductance of a straight rectangular conductor and
  mutual inductance of two parallel conductors within 2 % of the formulas.
  Two return paths (short under the trace, long beside it): at 1 kHz split
  by resistance, at 10 MHz at least 90 % under the trace (under the trace =
  copper within 2 mm of the signal-trace centre line, assumed, as 047 R4). Limit f → 0 equals
  the DC result of 036 within 1 %.
- R5: Size guard: before computing, estimate the dense matrix size; over
  4 GB: stop with `error E0950: PEEC matrix needs <n> GB (limit 4 GB); raise peec_grid_mm to at least <x> mm`.
  Condition number over 1e12: warning `PEEC matrix ill-conditioned (cond <c>); results may be inaccurate`.
- R6: Deterministic: same input gives identical output on one platform.

## Edge cases and errors

- `--freq 0`: handled as DC (036 path), no PEEC solve.
- Negative frequency: `error E0951: frequency must be >= 0 Hz`, exit 1.

## Affected areas

- `crates/lohuwika-layout/` (module `peec`), `docs/api/layout.md`, `CHANGELOG.md`.

## Out of scope

- Capacitance to the plane (later). Export of reduced models into circuit simulation (needs ENG-08). Near field (047).

## Decisions and assumptions

- 2026-12-08: Henry: EMC view wanted; his AI split it: PEEC here, view in 047.
- (assumed) Dense solver first; sparse or compressed methods only if 4 GB limit is too tight in practice.
- Error range E0950 to E0959.
- 2026-12-21: at 0.5 mm grid a 30 × 30 mm plane gives about 7200 segments, dense complex matrix ≈ 0.8 GB; 45 × 45 mm already passes 4 GB, 100 × 100 mm needs ≈ 100 GB. Fixture size is limited; default grid unchanged.
