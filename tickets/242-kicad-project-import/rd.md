# 242 - Read-only KiCad project import: schematic to netlist

- Status: in-progress
- Difficulty: expert (nets from wire geometry, sheets, symbol pins, model mapping)
- Task: INT-01
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/242-kicad-project-import
- Merge into: dev
- Needs: none
- Related: 025 (waits for this), 072 (`import asc`, same command family), 141 (project file), studio#003
- Decision: none
- Version impact: Y

## Goal

Simulate a KiCad 10 project without exporting a netlist by hand. KiCad need not
be installed. First step of INT-01 in [TASKS.md](../../docs/TASKS.md).

## Requirements

- R1: `lohuwika import kicad <file.kicad_pro|file.kicad_sch> [-o <file.cir>]` writes a
  netlist that `lohuwika run` accepts. Without `-o`: standard output.
- R2: Own reader of `.kicad_sch`, no KiCad code. Symbols with units, rotation and
  mirror, pins from the embedded `lib_symbols`, wires, junctions, buses,
  no-connect marks, local, global and hierarchical labels, power symbols, sheets
  used once or several times.
- R3: Net names as KiCad shows them (sheet path for local labels), ground `GND`
  and `0` become `0`. Two names that become equal get a warning with both.
- R4: Model of a symbol, first match wins: 1. entry in the project file
  `<project>.lohuwika.toml`, `[kicad.parts]`, `<reference> = "<library part>"` or a
  table with `part` and parameters; 2. symbol fields `Sim.Device`, `Sim.Type`,
  `Sim.Params`, `Sim.Library`, `Sim.Name`, `Sim.Pins`; 3. R, C and L from the field
  `Value`. `Sim.Enable` = 0 and "exclude from simulation" leave the symbol out.
- R5: Every symbol without a model is listed with reference and value; no netlist
  is written.
- R6: If `<project>.kicad_pcb` exists, pads and nets are compared with the
  schematic. Differences: warning per reference, netlist is still written.
- R7: No KiCad file is ever written.
- R8: Example `examples/kicad-rc/`: own small project (RC low-pass) and the same
  circuit as hand-written netlist. Docs `docs/api/import-kicad.md`.

## Edge cases and errors

Codes E1490 to E1499 (assumed).

- `error E1490: <file>: not a KiCad schematic`, also for a damaged file, exit 1.
- `error E1491: <n> symbols without a model: <ref> (<value>), ...`, exit 1.
- `error E1492: sheet file '<file>' of sheet '<name>' not found`, exit 1.
- `error E1493: [kicad.parts]: no symbol '<ref>' in the schematic`, exit 1.
- `error E1494: <file>: file version <v> is newer than supported (<max>)`, exit 1.
- Sheet that contains itself: `error E1495: sheet '<name>' contains itself`, exit 1.
- `warning W1490: <ref>: schematic and board differ: <what>`.

## Affected areas

- `crates/lohuwika-spice/` (new module `kicad/`), S-expression reader of
  `crates/lohuwika-layout/src/sexpr.rs` (move to a shared place, no copy),
  `crates/lohuwika-cli/` (`import kicad`), `examples/kicad-rc/`, `docs/api/`,
  `docs/TASKS.md` row INT-01, `docs/OPEN_QUESTIONS.md` (row `Sim.*` mapping),
  `CHANGELOG.md`.

## Out of scope

- Several boards (INT-02), parasitics from the board (INT-03), off-board devices
  (INT-09), live data over IPC (021), writing KiCad files, KiCad before 10.

## Decisions and assumptions

- 2026-12-22: own reader instead of `kicad-cli sch export netlist`: works without
  KiCad and in CI (assumed). `kicad-cli` is only used to make a reference netlist.
- 2026-12-22: project file before symbol fields, so the user can override a
  project without touching KiCad files (assumed).
- 2026-12-23: C2 needs a reference list made with `kicad-cli sch export netlist`: take this ticket only on a computer with KiCad 10, or commit the list first.
