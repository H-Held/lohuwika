# 178 - PCB copper as a coil in the simulation, from KiCad tracks and zones

- Status: in-progress
- Difficulty: expert (inductance of any copper shape, validation, link board to netlist)
- Task: INT-03, INT-04 (part: one chosen piece of copper as a coil)
- Requested by: Lucas
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/178-pcb-copper-coil
- Merge into: dev
- Needs: none (032 and 036 done)
- Related: 049 (PEEC, high frequency), 109 (PCB spiral from geometry values, done), 110, 033, 090 (via in pad)
- Decision: none
- Version impact: Y

## Goal

A coil drawn in KiCad copper can be used as an inductor in a simulation. The
tool calculates inductance and resistance from the real tracks and copper
zones of the saved board. No values typed by hand. 109 only covers regular
spirals with typed dimensions.

## Requirements

- R1: Layout config: `[[coil]]` with `name`, `from`, `to`. Each end is a pad
  (`"L1.1"`) or an area (`layer`, `from`, `to` box as in `[[dc_sink]]`).
  Optional `use = ["tracks", "zones"]`: which copper counts. Default: both.
  Pads and vias always count. Units and unknown keys as in the other tools.
- R2: `lohuwika layout coil <board> [--config <file>] [--json]`. Per coil:
  `inductance_nh`, `resistance_mohm` (DC, with vias, `temperature_c` of
  `[dc]`), `track_length_mm`, `zone_area_mm2`, `vias`, `layers`.
  `--compare` and `--save-baseline` work as in the other layout tools.
- R3: Method: current distribution from the DC solver of 036 at 1 A, then
  magnetic energy of that distribution with partial self and mutual
  inductances of the conductor pieces (Grover / Ruehli, as 049), across
  layers, sign by current direction. `L = 2 W / I²`. Tracks and zones use the
  same path, so a zone shaped like a track gives the same value.
- R4: Simulation: netlist directive `.board "<file.kicad_pcb>" [config="<file>"]`
  (path relative to the netlist) and `L<name> <n1> <n2> coil=<coil name>`.
  The engine gets L in series with the calculated R. Node 1 is the end `from`.
  Works in `run`, `test` and `.op`.
- R5: KiCad copper is the default source of both values. A typed inductance
  wins: `L1 a b 4.7u coil=ant` uses 4.7 uH, R stays calculated. One notice: `notice: L1: typed inductance used instead of coil 'ant' (<n> nH)`.
- R6: `--netlist <file>` of `layout coil` writes one `.subckt <coil name> p n`
  per coil with L and R, for use without the board file.
- R7: Accuracy: straight conductor within 2 % of the closed formula; square
  spiral within 10 % of the modified Wheeler formula (`modified_wheeler` of
  109); resistance within 1 % of `layout dc`.
- R8: Same input gives identical output on one platform. Size guard: above the
  limit of conductor pieces (measured, documented in `docs/api/layout.md`)
  stop before the calculation, do not run out of memory.
- R9: `docs/api/layout.md` states the limits of the model in plain words: DC
  current distribution, no skin and proximity effect, no winding capacitance,
  no eddy currents in other copper.

## Edge cases and errors

- Ends not connected on the chosen copper: `error E1480: coil '<name>': no copper path from <from> to <to>`, exit 1.
- Ends on different nets: `error E1481: coil '<name>': <from> is on net '<a>', <to> on net '<b>'`, exit 1.
- `coil=` without `.board`: `error E1482: <element>: coil=<name> needs a .board line`, with line number, exit 1.
- Coil name not in the config: `error E1483: <element>: no coil '<name>' in <config>`, exit 1.
- Too many pieces: `error E1484: coil '<name>' has <n> conductor pieces (limit <m>); raise grid_mm`, exit 1.
- Board or config missing or broken, unknown pad or layer: existing E0700 to E0705.
- Zone of another net over or under the coil: warning
  `coil '<name>': copper of net '<net>' overlaps on <layer>; real inductance is lower`.
- Unfilled zone: warning of `dc`, unchanged.
- Coil shorted by its own zone: the solver decides the current path; no
  special case.

## Affected areas

- `crates/lohuwika-layout/`: module `coil`, config, JSON.
- `crates/lohuwika-spice/`: `.board`, `coil=` (board values come in through an
  interface, no dependency on `lohuwika-layout`).
- `crates/lohuwika-cli/`: `layout coil`, resolve the board for `run` and `test`.
- `docs/api/layout.md`, netlist docs, `docs/TASKS.md`, `CHANGELOG.md`,
  one example with a small self-made KiCad 10 board.

## Out of scope

- Skin and proximity effect, frequency-dependent values (049).
- Parasitics of all nets (INT-03). Coupling between coils (`K`, ENG-08).
- Coils made of pad copper or across net ties. Cores and shields.
- Changing the board, drawing coils.

## Decisions and assumptions

- 2026-12-17: Lucas: KiCad copper can be calculated as a coil for simulations;
  default source are the KiCad tracks and zones.
- 2026-12-17: Own ticket, no wait for 049: the DC distribution exists (036) and
  is right at low frequency. 049 can share the partial-inductance formulas;
  whoever merges first puts them in a common module. (assumed)
- 2026-12-17: The user names the coil ends; no automatic detection of coils on
  the board. (assumed)
- 2026-12-17: codes E1480 to E1489 (assumed, free on `dev`).
