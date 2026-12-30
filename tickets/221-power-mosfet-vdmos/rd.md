# 221 - Power MOSFET model (VDMOS): gate resistance, nonlinear Cgd, body diode, leakage

- Status: in-progress
- Difficulty: expert (new device model, Newton stability at switching, reference data)
- Task: none
- Requested by: Henry
- Locked by: H-Held
- Base: dev
- Branch: ticket/221-vdmos
- Merge into: dev
- Needs: LoHuWiKa#216 (charge element `Q(V)` in the engine, for R3), LoHuWiKa#223 (commutation Newton fix, for R6)
- Related: 218 (temperature)
- Decision: none
- Version impact: Y

## Goal

`M` has level 1 only. Power FETs (IPD25N06S4L, 2N7002) need gate resistance,
nonlinear gate-drain capacitance (Miller), body diode, gate charge and
drain leakage below threshold. Add a VDMOS model compatible with the ngspice
VDMOS parameters, so old models of `bauteile.lib` can be used 1:1. Source: gap list of the Lichtmodul v1.3 part library (Henry, 2026-12-21), item L8, L10, L19.

## Requirements

- R1: `.model <name> VDMOS (...)` with at least ngspice parameters `vto kp lambda rd rs rg cgdmin cgdmax a cgs cjo is n bv rb`
  and for leakage `rds` (drain-source shunt) and `ksubthres` (weak inversion). Unknown parameter: existing model-parameter error.
- R2: Output characteristic Id(Vds) for 3 Vgs and transfer Id(Vgs) match an
  ngspice VDMOS run of the same model (offline CSV with version and command in
  the test folder) ≤ 1e-6 relative.
- R3: Gate charge: constant gate current into a VDMOS with drain load shows
  the Miller plateau; Qg total matches ngspice ≤ 2 %.
- R4: Body diode conducts reverse current as diode with `is n rb`.
- R5: Below threshold: drain current at Vgs = 0, Vds = 48 V and the slope of
  log(Id) over Vgs match an ngspice run of the same model ≤ 1 % relative, after
  subtracting GMIN·Vds on both sides. Defaults as ngspice: `ksubthres` 0.1,
  `rds` 1e15 Ohm.
- R6: Switching transient (inductive load, freewheel diode, 80 kHz) runs to
  the end without Newton failure.
- R7: Docs: netlist subset in `crates/README.md`, `docs/api/`.

## Edge cases and errors

- `cgdmin > cgdmax`: `E0540` `VDMOS <model>: cgdmin > cgdmax`, exit 1.
- `kp <= 0`: `E0541` `VDMOS <model>: kp must be > 0`, exit 1.

## Affected areas

- `crates/lohuwika-spice/` (model parse), `crates/lohuwika-core/src/sim/` (device), tests with ngspice CSV, docs

## Out of scope

- Temperature dependence (218). Thermal self-heating.

## Decisions and assumptions

- 2026-12-21: exit 1, not 2: `lohuwika --help` defines 1 = netlist or simulation error, 2 = invalid command line.
- 2026-12-21: ngspice VDMOS parameter names, so old models work (assumed).
- 2026-12-21: ngspice reference generated offline, CI does not need ngspice (same rule as 214).
- 2026-12-21: codes E0540, E0541 free on 2026-12-21 (assumed).
- 2026-12-21: `Needs` 216 and 223: R3 needs the charge element, R6 the Newton fix.
- 2026-12-21: `idss` removed: ngspice has no such VDMOS parameter (source `vdmos.c`), so old models could not use it. ngspice describes leakage with `rds`, `ksubthres` and body diode `is`.
