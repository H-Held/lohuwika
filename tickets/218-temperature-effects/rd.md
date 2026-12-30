# 218 - Temperature: `.temp`, `tc1`/`tc2`, diode and MOSFET temperature parameters

- Status: in-progress
- Difficulty: expert (device equations over temperature, defaults, golden data at 27 °C must stay)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/218-temperature
- Merge into: dev
- Needs: none
- Related: 037 (thermal board), 221, 222
- Decision: none
- Version impact: Y

## Goal

Temperature is fixed at 27 °C. `tc1`, `tc2` and other temperature parameters
have no effect (`docs/api/library.md`, "Limits"). Reverse current of diodes,
FET leakage and opamp offset over temperature cannot be simulated. Source: gap list of the Lichtmodul v1.3 part library (Henry, 2026-12-21), item L6, L19 (temperature part).

## Requirements

- R1: `.temp <degC>` and `--temp <degC>` set the circuit temperature. Default 27 °C.
- R2: Resistors: R(T) = R0·(1 + tc1·ΔT + tc2·ΔT²), ΔT = T − tnom, `tnom` default 27 °C.
- R3: Diode: saturation current with `eg`, `xti` (SPICE level-1 formula,
  `Is(T) = Is·exp((T/Tnom − 1)·eg/(n·Vt(T)) + (xti/n)·ln(T/Tnom))`, assumed,
  verify against ngspice; `eg` 1.11, `xti` 3), thermal voltage
  `Vt(T) = 0.02585 V·T/300.15 K` (same bytes at 27 °C), `bv` unchanged. Reverse current at 100 °C vs 25 °C matches the formula ≤ 1e-9 relative.
- R4: Level-1 MOSFET: `vto` and `kp` temperature rule as ngspice level 1 (document which).
- R5: `temp` in part expressions has the circuit temperature.
- R6: At 27 °C every existing test, example and golden case unchanged (same bytes).
- R7: `docs/api/library.md` "Limits" and `docs/api/` netlist page updated.

## Edge cases and errors

- `.temp` below −273.15 °C: `E0510` `temperature below absolute zero: <value>`, exit 1, no output file.
- Two different `.temp` lines: `E0511` `.temp given twice (line <a>, line <b>)`, exit 1.

## Affected areas

- `crates/lohuwika-spice/` (parse), `crates/lohuwika-core/src/sim/` (device models), `docs/api/`

## Out of scope

- Self-heating, thermal network (037). Temperature sweeps (`.step temp` may work via 064/`.step`, not required).

## Decisions and assumptions

- 2026-12-21: exit 1, not 2: `lohuwika --help` defines 1 = netlist or simulation error, 2 = invalid command line.
- 2026-12-21: formulas as SPICE level 1 / ngspice, so ngspice is an independent cross-check (assumed).
- 2026-12-21: codes E0510, E0511 free on 2026-12-21 (assumed).
- 2026-12-21: the engine puts GMIN = 1e-12 S across nonlinear branches (5e-12 A at 5 V), far above 1e-9 of the old reverse current; the check removes this known term.
- 2026-12-21: `Vt(T)` is tied to the fixed 0.02585 V of the importer so that 27 °C results do not change.
