# Changelog

Style: Keep a Changelog. Every entry ends with its version impact: `(X)`, `(Y)`
or `(Z)`. Rules: [docs/WORKFLOW.md](docs/WORKFLOW.md#versions).

## [Unreleased]

### Added

- 794 more tests, nearly all unit tests, for modules that had few or none: valid cases with values from a calculation or the
  documentation, and invalid input or limits with the exact error text. An independent review broke the code about 1400 times to see that the
  tests notice it. They found the bugs of the tickets 393 to 395 and 397. No change of the programs (LoHuWiKa#392). (Z)
- `lohuwika layout peec <board> --reduce <q> --ports <plus>:<minus>,... [--fmax <Hz>] -o <model.cir>`: passive
  reduced model of the PEEC network of `hf` (R and partial L, no capacitance) by multipoint PRIMA with a split
  congruence (node voltages of ports and parts, Kirchhoff-consistent current states). Checks passivity on a dense grid
  (E1144) and reports the port impedance error in dB up to `fmax`. Writes a SPICE subcircuit of C and VCCS elements
  that `lohuwika run` reads. New codes E1140 to E1145. New module `lohuwika_math::krylov` (`Basis`,
  `symmetric_eigen`) ([docs/api/layout.md](docs/api/layout.md), LoHuWiKa#080). (Y)
- `lohuwika layout field <board> --freq <list>`: high-frequency return current from the PEEC model of `hf`, the
  magnetic near field |H| in A/m above the board (Biot-Savart over the segments, height `[field] nearfield_mm`, default
  1 mm) and EMC hotspots per frequency: `return path`, `slot crossing`, `layer change`, `near field`. `--freq default`
  gives 1 kHz, 1 MHz, 10 MHz, 100 MHz. The viewer gets a frequency selector, a DC toggle (DC on the PEEC grid), an |H|
  overlay and hotspot marks. JSON key `hf` in the results. New errors E0943, E0944. The E0706 text for `--freq` with
  another tool names `hf and field`. New in the crate: module `lohuwika_layout::nearfield`, `field::emc`,
  `FieldConfig::nearfield_mm`; `field::run` and `field::viewer` take the HF part
  ([docs/api/layout.md](docs/api/layout.md#high-frequency---freq-lohuwika047), LoHuWiKa#047). (Y)
- `[parasitics] capacitance = "off"|"plane"|"full"` in `lohuwika-layout.toml`: the traces of `.board ... parasitics=` have their capacitance to
  the planes and, with `full`, to parallel traces, from the stack-up of the board and the field in the cross-section. The table names traces
  without a plane. Default `off`: same results and output as before. New error E1551
  ([docs/api/pcb-coils.md](docs/api/pcb-coils.md#capacitance-of-the-traces), LoHuWiKa#361). (Y)
- `.board "<file>" coupling=on`: the coils of a board (`coil=`) see each other. The mutual inductance of every pair comes from the copper,
  with the sign of `from` and `to`. Default `off`: same results and output as before. New error E1552; the text of E1489 names the
  option ([docs/api/pcb-coils.md](docs/api/pcb-coils.md#coupling-of-the-coils-coupling), LoHuWiKa#362). (Y)
- `.board "<file>" parasitics=off|selected|full`: the traces between the pads of a net have their resistance and partial
  inductance in the simulation, for the nets of the new config table `[parasitics]` or for all nets. Each part is at its own pad, a table
  before the run lists every net. Default `off`: same results and output as before. New error E1550; the text of E1489 names the
  new option ([docs/api/pcb-coils.md](docs/api/pcb-coils.md#traces-parasitics), LoHuWiKa#360). (Y)
- Tests for code that had none: a loop as the value of an element in `lohuwika live`, breaks and plated pads in `layout coil`, held pads and
  the colour range in `layout thermal`, all reasons of E1153 and the notice of an unchecked steady state in `.hb`, a fit of a fuse that misses
  its curve. Three old tests check more (TC-373-1 to TC-373-3). No change of the programs (LoHuWiKa#373). (Z)
- Tests of the tool `dc` against exact solutions: squares of several sizes, rectangles, right-angle bend (0.5587
  squares), ring and width step, with the convergence on finer grids. No change of the programs (LoHuWiKa#384). (Z)
- The runs of the motors, sources and controls at the limits of their parameters also check conservation laws: currents
  of the pins, energy balances with stored energy, Betz limit, diode and single-diode equations, charge of the cells.
  Tests with wrong parts and wrong tables show that the checks find errors. No additional runs at the limits, no change of the programs
  (LoHuWiKa#384). (Z)
- The test files of `lohuwika-cli` run as modules of 8 test programs instead of one program each, for a shorter build
  and test run; 34 stay programs of their own. Files, function names and checks are unchanged, the module name is new
  in front of the test names. `tests/test_targets.rs` reports a test file that is in no program or in two. Which
  program to name with `--test`: [docs/TESTING.md](docs/TESTING.md#test-programs). No change of the programs
  (LoHuWiKa#384). (Z)
- `scripts/test-levels.py`: count of all tests per level (unit, integration of a library, integration of the command
  line, end to end, doc), from the source without a build; `--csv`, `--check <cargo test log>`. Levels:
  [docs/TESTING.md](docs/TESTING.md#test-levels). No change of the programs (LoHuWiKa#384). (Z)
- `lohuwika route`: differential pairs (names `_P` and `_N`, `+` and `-`, or `[route.pairs]`) run side by side with the gap of their net class;
  serpentines give the nets of a `[[route.match]]` group the same length; `[route] order` names the nets that go first. Findings
  `pair_incomplete`, `pair_uncoupled` (exit 3 with `[route.pairs]`) and `match_failed` (exit 3). Boards with such net names get other tracks than before
  ([docs/api/route.md](docs/api/route.md#pairs-equal-lengths-order), LoHuWiKa#108). (Y)
- `lohuwika layout decoupling --reference --apply [--dry-run]` moves the capacitors to the reference layout of the
  manufacturer, in the KiCad that has the board open, and saves; a copy of the board stays next to it. Findings
  `reference_apply_blocked` and `reroute_needed`, errors E1325 to E1328
  ([docs/api/layout.md](docs/api/layout.md#apply-the-reference-layout---apply-lohuwika102), LoHuWiKa#102). (Y)
- `lohuwika session` runs a netlist step by step and changes values on the way, for example a potentiometer: JSON-RPC 2.0 on standard
  input and output with `load`, `advance`, `set_param`, `get`, `snapshot`, `restore` and `stop`. Rust: `Transient::resume`,
  `Transient::advance_while`, `Circuit::value`, `Simulation::set_param` ([docs/api/session.md](docs/api/session.md), LoHuWiKa#074). (Y)
- `lohuwika-mcp`: `create_part` (level `edit`) makes a new part in the library of the project (`--library <dir>`): part
  file, KiCad symbol and KiCad footprint, the pads calculated from the package name (IPC-7351) or given as a list,
  optional `reference_layout` and `power_states`. Checked before anything is written (libcheck, pins against pads,
  `kicad-cli`); nothing is overwritten. `get_part_template` (level `read`) gives the arguments for 11 categories. New
  error -32040 `part_refused` with E1430 to E1434
  ([docs/api/mcp.md](docs/api/mcp.md#tools-of-lohuwika114-new-parts), LoHuWiKa#114). (Y)
- `lohuwika-mcp`: images of the design for the AI (level `read`): `render_schematic_sheet`, `render_schematic_all`,
  `render_board_layers` (layers and part of the live board, exact in mm) and `render_board_3d`, as PNG with at most
  2048 x 2048 px ([docs/api/mcp.md](docs/api/mcp.md#tools-of-lohuwika023-images), LoHuWiKa#023). (Y)
- `lohuwika-mcp`: live activity stream of KiCad by polling the PCB every 200 ms (selection, add, move, modify,
  delete; `by` is `unknown`; no schematic events). `lohuwika-mcp watch [--json]` prints it for the human with the owner
  token; MCP tools `activity_subscribe`, `activity_read` (level `read`) only with `--share-activity`; day log
  `<project>-lohuwika/activity/<date>.jsonl` only with `--log-activity`. Slow clients get a `dropped` event after 1000
  missed events. `get_status` names `events: polling (PCB only)`. New error -32020 `activity_off`
  ([docs/api/mcp.md](docs/api/mcp.md#activity-stream-and-log), LoHuWiKa#026). (Y)
- `lohuwika-mcp` simulation tools (level `simulate`): `sim_run(analysis)` (netlist of the open KiCad project by
  `lohuwika import kicad` in a private temporary folder, `lohuwika run --progress=json`; run id, status, summary),
  `sim_status(run_id)` (status, percent; a run of more than 60 s answers `running` at once), `sim_read_waveform(run_id,
  signal, max_points)` (at most 20000 points, first and last kept), `sim_stop(run_id)`, `sim_run_tests(filter)`
  (`lohuwika test --json`, per test status, broken check, measured value and limit). KiCad files are only read
  ([docs/api/mcp.md](docs/api/mcp.md#simulation-tools), LoHuWiKa#025). (Y)
- `lohuwika test`: `--filter <text>` (tests whose name contains the text), `--netlist <file>` (replaces the key
  `netlist`); test report 1.2 with `failure.limit`, the broken limit ([docs/api/test.md](docs/api/test.md),
  LoHuWiKa#025). (Y)
- Part format: optional key `winding_return_radius` of `[inductor]` for toroids. `lohuwika layout stray` then takes the winding and
  its return wire as two round turns. With the parts of the source notes the ratios are 64 (drum against toroid) and 14 (return
  outside against on top). Parts without the key give the same voltages as before (LoHuWiKa#290). (Y)
- Netlists take `K<name> <L1> <L2> <k>` (coupled inductors, `M = k sqrt(L1 L2)`) and
  `F<name> <n+> <n-> <vsense> <gain>` (current-controlled current source) in `.tran`, `.ac`, `.op`, `.dc` and `.noise`,
  also in subcircuits and with `.param` and `.step`; results agree with ngspice within 1 %. New errors E1450 to E1459
  ([docs/api/coupled-and-current-controlled.md](docs/api/coupled-and-current-controlled.md), LoHuWiKa#331). (Y)
- Formulas of B sources and library parts run in the loops of the compiled solver, no longer one by one in the
  interpreter: the same CSV bits, `filt_l3` of suite50 1.40 times faster `solve_s`. A formula with a curve of a part
  file or more than 8 controls stays in the interpreter; `lohuwika run --timing` names it in the new key
  `interpreted`. New in the crates: module `lohuwika_core::expr` (tape, `evaluate`, moved from `lohuwika-spice`, which
  re-exports it), `Tape::check`, `Circuit::behavioural_current_tape`, `Circuit::behavioural_voltage_tape`,
  `SimResult::interpreted` ([docs/api/timing.md](docs/api/timing.md#formulas), LoHuWiKa#192). (Y)
- `lohuwika layout scenario <file.toml>`: a current through parallel fuses of a board until they blow, with the heat of
  the board; report with checks, plots, temperature maps and the status (datasheet or assumed) of every fuse value.
  Example with 8 and 10 fuses: [examples/fuse-cascade](examples/fuse-cascade/README.md)
  ([docs/api/layout.md](docs/api/layout.md#scenario-fuses-in-parallel-lohuwika039), LoHuWiKa#039). (Z)
- Power MOSFET model `VDMOS` for `M` with three nodes, parameters and defaults of ngspice: weak inversion, `rds`,
  series resistances, body diode with `rb` and breakdown, nonlinear gate-drain charge, N- and P-channel. Drain current
  within 1e-6 and gate charge within 2 % of ngspice 46. New errors E0540, E0541. New in the crates:
  `Circuit::vdmos_channel`, `Circuit::vdmos_gate_drain`, `VdmosChannel`, `VdmosGateDrain`
  ([docs/api/vdmos.md](docs/api/vdmos.md), LoHuWiKa#221). (Y)
- Fuses as library parts: `generic_fuse_blade_micro2`, `_mini`, `_regular`, `_maxi`, `generic_fuse_cart_5x20_*`,
  `generic_fuse_cart_6p3x32_*`, `generic_fuse_smd_0402_*`, `_0603_*`, `_1206_*`, `_2410_*` (fast and slow) with `rating_a`.
  They heat up with `I²·R(T)`, follow the time windows of their family, blow earlier in a hot place (`t_ambient`, also
  from the table of `lohuwika layout thermal --csv`) and stay open. The run prints
  `fuse F1 blew at t = ... s, I = ... A, T_element = ... °C`. New in the part format: `[fuse]`; new errors E0920 to E0922.
  New: `lohuwika-libcheck list`, `lohuwika-libcheck check --datasheet-points <csv> <part.toml>`. New in the crates:
  `part::fuse`, `Simulation::fuses`, `parts::FuseCheck` ([docs/parts/fuses.md](docs/parts/fuses.md), LoHuWiKa#038). (Y)
- `.options reduce=1`: before a transient, resistors in series, resistors in parallel and capacitors in parallel become
  one element when nothing in the netlist needs their single values. All result columns stay; a notice tells how many
  elements were merged. Off by default: without it every output keeps its bits. New error `.options reduce: expected 0
  or 1`. New in the crates: `Settings::reduce`, `Circuit::keep_net`
  ([docs/api/reduce.md](docs/api/reduce.md), LoHuWiKa#358). (Y)
- `lohuwika layout thermal`: temperature of the board over time (`--t-end`) and at the end (`--steady`) from the loss of
  the copper and of parts (`[[heat_source]]`), with convection, radiation and `[[fixed_temperature]]`. Hot copper has
  more resistance and moves the current. CSV per step with the energy balance (`--csv`), images (`--png-every`),
  viewer with a time slider (`--view`). New errors E0910 to E0912
  ([docs/api/layout.md](docs/api/layout.md#tool-thermal-temperature-over-time-lohuwika037), LoHuWiKa#037). (Y)
- `lohuwika live <board.kicad_pcb> --live <target>`: runs the layout checks again after every change of a KiCad board
  and sends one JSON line per check with what changed (`--checks`, `--config`). With `--netlist` and `--mc` a Monte
  Carlo analysis follows; `[[live.param]]` in `lohuwika-layout.toml` gives elements of the netlist the trace
  resistance or loop inductance of the layout (`--seed`, `--jobs`, `--library`). A new change stops the analysis of
  the state before; every line has its `board_rev`. New errors E1420 to E1424
  ([docs/api/live.md](docs/api/live.md#live-layout-lohuwika-live), LoHuWiKa#113). (Y)
- `.hb <f0> <harmonics>`: periodic steady state by harmonic balance, amplitude and phase of every harmonic without a
  simulation of the start-up; `--hb-time <file>` writes one period. The run compares the result with twice as many
  harmonics and with a transient that starts in it, and warns or refuses. New errors E1150 to E1157. New in the
  crates: module `sim::circuit::hb` with `Circuit::harmonic_balance`, `Simulation::hb`
  ([docs/api/hb.md](docs/api/hb.md), LoHuWiKa#083). (Y)
- Copper of a KiCad board as a coil in the simulation: `L1 a b coil=ant` with `.board "x.kicad_pcb"` takes inductance and
  DC resistance from the tracks and zones between two ends (`[[coil]]` in `lohuwika-layout.toml`). In `run` with every
  analysis, `test`, `robust`, `fit`, `report`, `import asc` and in the key of stored results. New tool `lohuwika layout coil`
  with `--netlist <file>` for one subcircuit per coil. Direct current: no skin and proximity effect, no winding
  capacitance. New errors E1480 to E1489. New in the crates: `lohuwika_layout::coil`,
  `lohuwika_spice::board` ([docs/api/pcb-coils.md](docs/api/pcb-coils.md),
  [docs/api/layout.md](docs/api/layout.md#tool-coil-inductance-of-copper-lohuwika178), LoHuWiKa#178). (Y)
- Circuit temperature: `.temp <degC>` and `run --temp <degC>`, default 27. Resistors (`tc1`, `tc2`, `tnom`), diodes
  (`eg`, `xti`, `tnom`) and MOSFETs (`phi`, `tnom`) follow it, also in library parts; `.dc temp` changes the results
  now; `temp` in parts, `temper` in netlists and the die temperature of power monitors are the circuit temperature.
  BJT, switches and parts with an own temperature drive do not follow it: notice. At 27 degC all results stay. New
  errors E0510, E0511. `.temp` works without `.noise` too. New in the crates: `ImportOptions::temperature`,
  `ImportOptions::flatten`, `netlist::flatten_at`, `Simulation::temperature`, `Circuit::set_temperature`
  ([docs/api/temperature.md](docs/api/temperature.md), LoHuWiKa#218). (Y)
- PCB edit tools in `lohuwika-mcp` (level `edit`): `pcb_place_footprint`, `pcb_move_item`, `pcb_add_track`,
  `pcb_add_via`, `pcb_delete_items`, `pcb_set_field`. One undoable KiCad commit per call, dropped on any failure; the
  answer has `commit_id`, created, changed (before, after) and deleted UUIDs. Locked items, unknown nets and duplicate
  references are refused before any write. Footprints are read from the project or global `fp-lib-table`. Edits wait
  for the owner by default: `--confirm on|off`, new commands `lohuwika-mcp confirm <call id>` and `lohuwika-mcp
  pending`, control commands `confirm` and `pending`; after 60 s `edit not confirmed within 60 s`. New error codes
  -32011 `edit_refused`, -32012 `edit_not_confirmed`; -32008 `no_document` as in LoHuWiKa#024. `lohuwika-mcp` now depends on
  `lohuwika-sexpr` ([docs/api/mcp.md](docs/api/mcp.md#pcb-edit-tools-lohuwika022), LoHuWiKa#022). (Y)
- `lohuwika route` post steps on an existing board, without routing: `--via-pullback` (vias off pads, joined by short
  tracks), `--zone-vias` (one via per SMD pad of a net with a zone, rework clearance 0.6 mm), `--shield
  <victim>,<aggressor>` (GND vias between two tracks that run side by side), `--stitch <net>` (vias of a zone net on a
  2.5 mm lattice). Config `[route.post]` (`stitch_pitch_mm`, `zone_via_clearance_mm`, `shield_pitch_mm`,
  `shield_net`). New error E1365 `net '<n>' has no zone`; `route: nothing to do`. New module `lohuwika_route::post`,
  `Options::post` ([docs/api/route.md](docs/api/route.md#post-steps), LoHuWiKa#240). (Y)
- Monte Carlo and worst case of library part parameters: `.tol X<inst>.<param> <percent> [dist=uniform|gauss]`
  varies a `real`, adjustable parameter of a part instance in `--mc` and `--wc` (needs `--library`), inside its
  `min`/`max`; one CSV column `x<inst>.<param>` after the R, C and L. The project file item
  `{ param = "<device>.<parameter>", percent = <p> }` gives that line instead of E1545. New errors E1065 to E1069;
  E1062 also for an unknown part instance and a missing library; E1545 only for a `.param` of the netlist, with the
  text `... vary the R, C and L of the netlist and the parameters of devices`. New in `lohuwika-spice`:
  `tolerances_with_parts`, `tolerance_errors`, `tolerates_part_parameters`, `PartTarget`, fields `params` and
  `bounds` of `Toleranced` ([docs/api/tolerance.md](docs/api/tolerance.md#part-parameters), LoHuWiKa#336). (Y)
- `lohuwika-mcp` layout tools (LoHuWiKa#042): `layout_loops`, `layout_decoupling`, `layout_crossings`, `layout_dc`
  (level `read`) run `lohuwika layout` on a copy of the live board and answer its `--json` text byte for byte;
  default `detail` `summary`; `save_baseline` and `compare` use the baselines of the project folder.
  `layout_config_set` (level `edit`) adds or changes `[[loop]]`, `[[decoupling]]` and `[[crossings.class]]` entries
  of `lohuwika-layout.toml`, checked against the live board. New error code -32030 `layout_error`
  ([docs/api/mcp.md](docs/api/mcp.md)). (Y)
- `lohuwika-mcp` tools `run_drc` and `run_erc` (level `read`): KiCad DRC of a copy of the live board (by IPC
  `SaveCopyOfDocument`, with the project's `.kicad_pro` and `.kicad_dru`) and ERC of the saved schematic through
  `kicad-cli --format json --units mm`; findings with severity, type, description, position in mm and item UUIDs,
  counts, `clean`. Time limit 120 s, `KICAD_CLI`. New error codes -32008 `no_document`, -32009 `check_failed`,
  -32010 `check_timeout` ([docs/api/mcp.md](docs/api/mcp.md), LoHuWiKa#024). (Y)
- `lohuwika import kicad <file.kicad_pro|file.kicad_sch> [-o <file.cir>]`: KiCad 10 project to netlist, read only,
  without KiCad. Own reader of `.kicad_sch`: units, rotation and mirror, embedded symbols, wires, junctions, buses,
  labels, power symbols, sheets used more than once; net names as KiCad 10 shows them. Models from `[kicad.parts]` of
  `<project>.lohuwika.toml`, the `Sim.*` fields or `Value`; the board `<project>.kicad_pcb` is compared with the
  schematic. New errors E1490 to E1498, warning W1490. New in the crates: `lohuwika_spice::kicad` (`import`, `nets`,
  `compare_board`), crate `lohuwika-sexpr` (the S-expression reader, moved from `lohuwika-layout`, which re-exports
  it). Example `examples/kicad-rc` ([docs/api/import-kicad.md](docs/api/import-kicad.md), LoHuWiKa#242). (Y)
- Project file format 1.0 (`<project>.lohuwika.toml`): `[[devices]]` (library parts on nets or on KiCad connector
  pins, from the KiCad netlist export `kicad_netlist`), their `stimulus`, `[[sweep]]` (up to 3 parameters, device
  parameters too), `[tolerance]` (`.tol` items with `n`, `seed` or `wc`), optional `format_version`. `lohuwika run
  <project>` runs the netlist with these lines; `lohuwika test` uses the devices, a test `stimulus`, device probes
  (`fan.speed` in the unit of the signal, `i(fan.v12)`) and `{ limit_violations = <n> }`. New command `lohuwika
  check-project [--library <dir>]... [--json]`: every check without a simulation, all problems with file, line and key
  path (JSON `project_check_version` 1.0). New codes E1500 to E1548. New field `unit` of `ParamDef` in
  `lohuwika-libformat`; new `with_project_lines` in `lohuwika-spice`. Example `examples/fan-board`
  ([docs/api/project.md](docs/api/project.md), LoHuWiKa#335). (Y)
- `lohuwika layout hf <board> --freq <list>`: current distribution in the copper per frequency by PEEC, with the
  resistance of `dc` and partial self and mutual inductances of all segments, also across layers. Complex current per
  segment, |J| and phase per cell, current and voltage per port. `--freq` takes `1e3,1e6` or
  `log:<from>:<to>:<per_decade>`; 0 Hz is the `dc` result. Config `[hf] peec_grid_mm` (default 0.5). Stops before the
  dense matrices exceed 4 GB (E0950), warns above condition number 1e12. New errors E0950, E0951, E0952. New in the
  crate: module `lohuwika_layout::peec`, `Options::freq`, `Config::hf`
  ([docs/api/layout.md](docs/api/layout.md#tool-hf-high-frequency-current-peec-lohuwika049), LoHuWiKa#049). (Y)
- MCP server `lohuwika-mcp` (new crate `crates/lohuwika-mcp`): `serve --stdio` and `serve --http 127.0.0.1:<port>`
  with `initialize`, `tools/list`, `tools/call`; tools `get_status`, `kicad_get_version`, `lohuwika_version`. KiCad 10
  over the IPC API (own NNG and protobuf code), version checks of KiCad, fork and LoHuWiKa, session and owner tokens in
  user-only files, Bearer token and Origin check, permission levels `read`, `simulate`, `edit`, `git`, owner control
  channel, trace with `--trace`. New in `lohuwika-core`: `version::check_against`. New dependency `getrandom`
  ([docs/api/mcp.md](docs/api/mcp.md), LoHuWiKa#021). (Y)
- Charge models in library parts: element `type = "charge"` with `q`, a charge in C as an expression of `V()` and
  parameters; its current is `dq/dt`, integrated as charge, so a nonlinear `q` moves exactly `q(end) - q(start)`.
  `ddt(x)` in `expr` of `B` elements and outputs. New errors `E0500 ddt() is only allowed in part expressions` (netlist,
  exit 1) and `E0501 charge element <name>: missing q`; `ddt()` elsewhere in a part is E0082. `ddt` is now a reserved
  name. New part `generic_capacitor_dc_bias`. Crates: `Circuit::charge`. A circuit with a charge element runs in the
  general transient solver ([library/SPEC.md](library/SPEC.md#93-elements-modelelements), LoHuWiKa#216). (Y)
- `.options linexact=1`: a circuit that is linear as a whole (R, C, L, coupled inductors, sources with DC, pulse,
  PWL or trace waveforms) is stepped with the exact solution of each step (matrix exponential, Padé (13, 13) with
  scaling and squaring); faster on small dense linear networks, slower on long sparse ladders. Other circuits run on
  the normal solver with the warning `linexact: circuit not eligible: <reason>`. New error `.options linexact:
  expected 0 or 1`. New in the crates: `Settings::linexact`, backend `linexact`, `lohuwika_math::expm`
  ([docs/api/linexact.md](docs/api/linexact.md), [docs/design/081-exact-steps.md](docs/design/081-exact-steps.md),
  LoHuWiKa#081). (Y)
- Diode breakdown knee `nbv` in library parts: element `D` takes `nbv` like a netlist `.model d`. `nbv` <= 0 is the
  new error `E0545 diode <model>: nbv must be > 0`, exit 1 ([library/SPEC.md](library/SPEC.md#92-primitive-elements),
  LoHuWiKa#222). (Y)
- `lohuwika run --steady <signal> --period-cache` replays the cycles of a settled circuit and simulates only a share of
  them as a check; `--cache-q`, `--cache-guard`. Approximate within the tolerances of `--steady`; the first line of the
  CSV is then a comment. `--progress=json`: `patterns.cache` with the counters and the new field `skipped_periods`. New
  errors E0370, E0371, E0372, warnings W0370, W0371, W0372. New in the crates: module `period_cache`,
  `Settings::period_cache`, `SimResult::period_cache`, `Step::cache`
  ([docs/api/period-cache.md](docs/api/period-cache.md), LoHuWiKa#031). (Y)
- `lohuwika fit <netlist>`: finds parameters of library parts with which the simulation matches a measurement file
  (`--library`, `--measurement`, `--param`, `--target`, `--weight`, `--max-iter`, `--output`, `--write-params`). JSON
  report with standard errors and the quality of every target; parameters that the data do not give are named with the
  reason. New errors E0290 to E0298, E0300, E0301, warnings W0290, W0291. New in the crates:
  `lohuwika_math::levenberg`, `PartLibrary::parameter`, `PartLibrary::set_parameter`, `PartParameter`,
  `PartView::signal_unit` ([docs/api/fit-parameters.md](docs/api/fit-parameters.md), LoHuWiKa#013). (Y)
- Motors as generators: `generic_motor_dc` 0.3.0 has the drives `shaft_torque` and `shaft_speed` (feature
  `speed_input`) and the signals `torque_shaft`, `p_shaft` and `mode`; the results without them stay. New parts
  `generic_motor_bldc_3ph` (phase voltages, sine or trapezoidal back-EMF) and `generic_motor_hub_bldc` (scooter with
  controller, regenerative braking and speed control). Expressions of a part can read an `enum` parameter as the
  place of its word ([docs/parts/generator-motors.md](docs/parts/generator-motors.md), LoHuWiKa#017). (Y)
- Library parts `generic_lamp_incandescent` (tungsten filament with inrush) and `generic_potentiometer` (linear and
  audio tapers). `generic_led` 0.2.0: features `datasheet_point` and `thermal`, drive `ambient_temp`, signals; it is a
  `subcircuit` now, so the short names `is`, `n`, `rs` of the diode are no parameters any more.
  `generic_led_strip` 0.2.0: drive `dim` and signals
  ([docs/parts/led-lamp-potentiometer.md](docs/parts/led-lamp-potentiometer.md), LoHuWiKa#234). (Y)
- Library parts `generic_relay` (coil, changeover contact, pull-in and drop-out, operate and release time) and
  `generic_button_push` (drive `pressed`), both with the feature `bounce` whose times follow from a `seed`
  ([docs/parts/relay-button.md](docs/parts/relay-button.md), LoHuWiKa#015). (Y)
- Library part `generic_power_supply_lab`: laboratory supply with voltage, current limit and enable as drives,
  slew rate, optional sink current and the signals `mode`, `v_out`, `i_out`, `p_out`, `v_set_eff`,
  `i_limit_eff` ([docs/parts/lab-supply.md](docs/parts/lab-supply.md), LoHuWiKa#235). (Y)
- Library part `generic_solar_panel`: single-diode model from `voc`, `isc`, `vmp` and `imp`, with irradiance and cell
  temperature as drives, feature `shading` with three substrings and bypass diodes
  ([docs/parts/solar-panel.md](docs/parts/solar-panel.md), LoHuWiKa#236). (Y)
- Library parts `generic_motor_ac_3ph` (three-phase induction motor, star or feature `delta`) and `generic_motor_ac_1ph`
  (main and auxiliary winding for a capacitor): two-axis models with the drive `load_torque`, currents, flux linkages,
  torque, slip, powers and losses as signals
  ([docs/parts/induction-motors.md](docs/parts/induction-motors.md), LoHuWiKa#231). (Y)
- `generic_motor_dc` 0.2.0: load torque and ambient temperature as drives (`load_torque`, `ambient_temp`), 14 signals
  from `speed` to `efficiency` with a closed power balance, features `brush_drop`, `coulomb_friction` and
  `thermal`. All parameters have a `max` now, far above real motors. Without features the results stay the same
  within the solver tolerance ([docs/api/library.md](docs/api/library.md#motors), LoHuWiKa#014). (Y)
- `lohuwika layout stray`: estimated voltage that the stray field of inductors induces in sensitive tracks, the
  10 worst tracks, and findings for air gaps, toroid windings and PCB spirals without a plane; `--victims`,
  `--sim`. Config `[[sensitive]]`, `[[inductor]]`, `[stray]`, new errors E1380, E1381. New in the crate:
  module `stray`, `Options::victims`, `config::StrayInductor`, `config::StrayRules`
  ([docs/api/layout.md](docs/api/layout.md#tool-stray-stray-field-of-inductors-lohuwika110), LoHuWiKa#110). (Y)
- Library part `generic_servo_hobby`: pulse width to angle, limited speed, stall under the drive `load_torque`, supply
  current from motion and torque, undervoltage ([docs/parts/servo.md](docs/parts/servo.md), LoHuWiKa#233). (Y)
- Library part `generic_wind_turbine`: rotor with power coefficient over tip speed ratio, inertia, gear, generator with DC
  output, drive `wind_speed`, features `rectifier` and `power_limit`
  ([docs/parts/wind-turbine.md](docs/parts/wind-turbine.md), LoHuWiKa#237). (Y)
- Power monitor with I²C `generic_power_monitor_20bit_i2c` (compatible with INA228): the part decodes
  transfers from the voltages at SDA and SCL, takes its address from A0 and A1, has the pin ALERT, and
  ignores a transfer that breaks the bus timing, with the notice `I2C timing violation`. Example
  `ina228-shunt`. New in the part format: `[registers.i2c]`. New in the crates:
  `lohuwika_core::power_monitor::i2c`, `Circuit::power_monitor_i2c`
  ([docs/api/power-monitor.md](docs/api/power-monitor.md#i2c), LoHuWiKa#238). (Y)
- `generic_motor_stepper` 0.2.0: load torque as a drive (`load_torque`), 14 signals from `angle` and `steps` to
  `p_loss_fric`, feature `detent` (`t_detent`). Lost steps under overload show in `steps`. All parameters have a `max`
  now, far above real motors. Without the feature the results stay the same
  ([docs/api/library.md](docs/api/library.md#motors), LoHuWiKa#232). (Y)
- Driving quantities of parts (`[[drives]]`, part format 0.2) and the netlist directive `.stim` with the modes
  `constant`, `steps`, `ramp`, `pwl`, `sine`, `profile` and `random`. Measurement files with units
  (`time[s],speed[rpm]`) for `pwl` and for `[[tests.expect]]`. Synthetic profiles `day_irradiance`, `gusty_wind`
  and `urban_scooter_drive`. New errors E0260 to E0273, warning W0260. New in the crates:
  `lohuwika_libformat::measurement`, `lohuwika_libformat::stimulus`, `Interference::CutSine`, `noise::low_pass`,
  `ImportOptions::stop`, `Simulation::clamps`, `Simulation::stimulus_files`
  ([docs/api/library.md](docs/api/library.md#driving-quantities), LoHuWiKa#012). (Y)
- `lohuwika run --shoot auto --steady <signal>`: the period comes from the pattern of a signal; the exact period of a
  source is used when it fits. New errors E0361, E0364, E0368. New in the crates: `Circuit::find_period`,
  `FoundPeriod`, `ShootStart`, `ShootSettings::start`
  ([docs/api/shooting.md](docs/api/shooting.md#period-from-a-signal-auto), LoHuWiKa#173). (Y)
- `lohuwika run --shoot <period>` starts a run in the periodic steady state, without a simulation of the
  start-up; options `--shoot-iter`, `--shoot-tol`. The first line of the CSV is then a comment, which `emi` and
  `layout loops --sim` skip. New errors E0360, E0362, E0363, E0365, E0366, E0367. New in the crates:
  `Circuit::shoot`, `ShootSettings`, `ShootResult`, `Settings::shoot`, `SimResult::shoot`
  ([docs/api/shooting.md](docs/api/shooting.md), LoHuWiKa#030). (Y)
- Batteries `generic_battery_li_nmc`, `generic_battery_li_lfp`, `generic_battery_lead_acid`, `generic_battery_nimh` and
  `generic_battery_primary_alkaline`: packs with state of charge, two RC pairs, limits for charge and discharge, features
  `protection` and `temperature`, 15 signals. Synthetic values and curves
  ([docs/api/library.md](docs/api/library.md#batteries), LoHuWiKa#016). (Y)
- Small-signal analysis: `.ac dec|oct|lin <points> <fstart> <fstop>` with sources `ac <mag> [<phase>]` prints
  magnitude and phase of every net, with `lohuwika run --ac-format ri` real and imaginary part; `.meas ac` with
  `max`, `min`, `pp`, `find` and `when`. New errors E1160, E1161, E1162, E1163. New in the crates:
  `Circuit::small_signal`, `Linear`, `AcError`, `Circuit::small_signal_admittance`, `Circuit::no_small_signal`,
  `Circuit::small_signal_name`, `Circuit::small_signal_gradient`, `sim::complex_lu`, `AcSweep`,
  `Simulation::element_of`, `lohuwika_math::complex`
  ([docs/api/ac-analysis.md](docs/api/ac-analysis.md), LoHuWiKa#065). (Y)
- Loop gain: `.loop <probe>` next to `.ac` prints the loop gain at a voltage source in the loop (double injection of
  Middlebrook), phase margin and gain margin on standard error. New in the crates: `Linear::loop_gain`,
  `LoopMargins`, `Margin`, `LoopProbe`, `AcSweep::probe`
  ([docs/api/loop-gain.md](docs/api/loop-gain.md), LoHuWiKa#239). (Y)
- Noise analysis: `.noise v(<out>[,<ref>]) <source> dec|oct|lin <points> <fstart> <fstop>` prints the noise density at
  the output and as a signal of the source, `--noise-detail` the contribution of every element, and the noise
  over the range goes to standard error. Thermal, shot and channel noise, flicker noise with the new MOSFET
  model parameters `kf` and `af`; `.temp` for the thermal noise. New errors E1170, E1171. New in the crates:
  `Linear::noise`, `Linear::noisy_devices`, `NoiseSetup`, `NoisePoint`, `Circuit::mosfet_flicker`,
  `ComplexLu::solve_transposed`, `NoiseSweep`, `Simulation::noise`
  ([docs/api/noise-analysis.md](docs/api/noise-analysis.md), LoHuWiKa#066). (Y)
- Pole-zero analysis: `.pz <in+> <in-> <out+> <out-> vol|cur pol|zer|pz` prints the poles and zeros of a transfer
  function in Hz, and says when one is not certain, when the circuit is not stable and when poles and zeros
  cancel. New errors E1180, E1181, E1182, E1183, E1184. New in the crates: `Linear::poles`, `Linear::zeros`,
  `PoleZeroSetup`, `PoleZeroList`, `PoleZeroRoot`, `PoleZeroError`, `ComplexLu::log_derivative`, `PoleZero`,
  `MAX_PZ_NODES`, `Simulation::pz` ([docs/api/pole-zero.md](docs/api/pole-zero.md), LoHuWiKa#067). (Y)
- Power monitor with SPI `generic_power_monitor_20bit_spi` (compatible with INA229): the part decodes SPI
  frames from its pin voltages, warns about a clock above 10 MHz and has the pin ALERT. Example
  `ina229-shunt`. New in the part format: `[registers.spi]`, `[registers.alert]`. New in the crates:
  `lohuwika_core::power_monitor::spi`, `Circuit::power_monitor_spi`, `Circuit::power_monitor_alert`,
  `PowerMonitor::alert_pulls_low`. `lohuwika run` and `lohuwika test` print the notices of the engine
  ([docs/api/power-monitor.md](docs/api/power-monitor.md#spi-and-alert), LoHuWiKa#099). (Y)
- `lohuwika run --progress=json` and `--progress-interval <s>`: JSON lines on standard error with time, steps,
  estimated remaining time and the state of `--steady` while the run goes on. New errors E0340, E0341. New
  in the crates: `RowSink::step`, `Step`, `Circuit::run_table_watched`, `Circuit::device_count`,
  `PatternReport::cycles_compared`
  ([docs/integration/PROGRESS_JSON.md](docs/integration/PROGRESS_JSON.md), LoHuWiKa#019). (Y)
- State machines of parts (`[model.state_machine]`) run in the engine and in `lohuwika library-test`. Threshold
  crossings and timeouts are found to 10 ps, whatever the largest step. New columns `s(<instance>.state)` and
  `s(<instance>.<variable>)`, new error E0234; E0208 is not used any more. New in the crates:
  `Circuit::machine_slots`, `Circuit::state_machine`, `StateMachineDef`
  ([docs/api/library.md](docs/api/library.md#state-machines), LoHuWiKa#229). (Y)
- `lohuwika run --cosim`: pin modes `dac` (the endpoint sets a voltage or switches the output off with the
  new message `analog`) and `touch` (the engine sends `edge` from thresholds). Two new capabilities, protocol
  version stays `0`, runs without such pins are unchanged. `lohuwika-core`: `Circuit::analog_driver`,
  `Transient::analog`, `AnalogSegment` ([docs/api/cosim.md](docs/api/cosim.md#pins),
  [DRAFT.md](docs/protocol/DRAFT.md#915-analog), LoHuWiKa#243). (Y)
- `lohuwika fit rational <data.csv> --order <n>`: a measured or computed impedance or transfer curve over
  the frequency becomes a subcircuit for `.tran`, by vector fitting; `--form rlc`, `--kind transfer`,
  `--passive`. New errors E1130 to E1133. New in the crates: modules `linalg` and `vector_fit` in
  `lohuwika-math` ([docs/api/fit-rational.md](docs/api/fit-rational.md), LoHuWiKa#079). (Y)
- Noise sources of parts (`kind = "noise_source"`: white, pink, burst, ripple, esd) run in the engine and in
  `lohuwika library-test`; the same `seed` gives the same series. New error E0232, module
  `lohuwika_core::noise` ([docs/api/library.md](docs/api/library.md#noise-sources), LoHuWiKa#230). (Y)
- `lohuwika-core`: `Plans`, `Settings::plans`, `Circuit::set_value`; `lohuwika-spice`: `changed_values`,
  `Simulation::set_values` (LoHuWiKa#198). (Y)
- `lohuwika run --record on-fail` and `--record pre-post=<x>,<y>` with `.step`, `--mc`, `--wc`: only the rows
  of runs with a failed `.check`, or only those around the failure. New errors E1075, E1076
  ([docs/api/table-file.md](docs/api/table-file.md#only-failed-runs), LoHuWiKa#197). (Y)
- `lohuwika-spice`: `measure::Watch` tells while a run goes that a check is sure to fail (LoHuWiKa#197). (Y)
- `lohuwika layout decoupling`: a list of supply pins per IC (`power_pins`, `caps`, `shared`), input and output
  loop of buck converters (`[[hot_loop]]`, `[hot_loop_rules]`), and `--reference`: capacitors against the
  reference layout of the manufacturer in the library part of the IC (`[[ic]]`). Part format 0.2: optional
  `[reference_layout]`. New errors E1320, E1321. New in the crates: `Options::reference`, `config::HotLoop`,
  `config::HotLoopRules`, `config::IcPart`, `PartInfo::reference_layout`
  ([docs/api/layout.md](docs/api/layout.md#hot-loops-and-reference-layout-lohuwika101), LoHuWiKa#101). (Y)
- `lohuwika layout decoupling`: distance and loop of decoupling capacitors to their IC, rated `good`, `ok`
  or `bad`; `--assign C5:U3 --save-config` writes the config entries. Config `[[decoupling]]`,
  `[decoupling_rules]`, new codes E0720, E0721
  ([docs/api/layout.md](docs/api/layout.md#tool-decoupling-capacitors-at-their-ic-lohuwika034), LoHuWiKa#034). (Y)
- `lohuwika layout kelvin <board> --dc`: sense error of current shunts in percent and of voltage taps in mV
  (feedback, comparator references) from the DC current distribution. Config `[[sense]]`,
  `max_error_pct` in `[[kelvin]]`, new errors E0742, E0743. New in the crate: `Options::dc`, `kelvin::run_dc`,
  `config::SenseTap`, `Direction::NearZero`
  ([docs/layout/kelvin.md](docs/layout/kelvin.md#what-a-wrong-tap-costs---dc), LoHuWiKa#086). (Y)
- `lohuwika layout loops`: area, length and estimated inductance of current loops, through the pad
  centres and along the copper; `--suggest --nets` lists the pads, `--sim` takes the slope of the
  current from a simulation. New codes E0710, E0711, E0712
  ([docs/api/layout.md](docs/api/layout.md#tool-loops-current-loops-lohuwika033), LoHuWiKa#033). (Y)
- `lohuwika layout kelvin <board>`: checks where the sense tracks leave the pads of a current shunt,
  their symmetry and how they run to the measuring part; `--suggest` writes the config entries.
  Config `[[kelvin]]`, errors E0740, E0741. New in the crate: modules `copper`, `kelvin`,
  `Footprint::value`, `Footprint::net_ties` ([docs/layout/kelvin.md](docs/layout/kelvin.md),
  LoHuWiKa#085). (Y)
- `lohuwika run --live stdout|file:<path>|tcp:127.0.0.1:<port>` with `--mc` or `.step`: one JSON line per
  finished run and running statistics with histogram, yield and worst runs. New errors E1410 to E1412
  ([docs/api/live.md](docs/api/live.md), LoHuWiKa#112). (Y)
- `lohuwika emi <result> --probe <node>`: conducted emissions from 150 kHz to 30 MHz with a receiver of
  9 kHz bandwidth (peak, quasi-peak, average), limits of CISPR 32 class A and B and CISPR 25 class 5 or
  an own file, image and JSON, also as source of `lohuwika report`. New errors E1350 to E1355. New parts
  `generic_lisn_50uh` and `generic_lisn_5uh`, example `emi-buck`. New in the crates:
  `lohuwika_core::emi`, `lohuwika_math::fft::Plan` ([docs/api/emi.md](docs/api/emi.md), LoHuWiKa#105). (Y)
- Power monitor `generic_power_monitor_20bit` (compatible with INA228): conversion times, averaging and
  all registers as in the chip, with current, power, energy and charge. New in the part format:
  `[registers]`. New in the crates: `lohuwika_core::power_monitor`, `Circuit::power_monitor`,
  `Transient::power_monitor`, error E0358 ([docs/api/power-monitor.md](docs/api/power-monitor.md),
  LoHuWiKa#098). (Y)
- Transfer functions as controlled sources: `E` and `G` with `laplace=<H(s)>` up to order 20, with one
  delay factor `exp(-s*T)`. New errors E1120 to E1124. New in the crates: `Circuit::delayed_voltage`,
  `Resolver::laplace` ([docs/api/laplace.md](docs/api/laplace.md), LoHuWiKa#078). (Y)
- `lohuwika import asc <file.asc> [-o <file.cir>] [--symbols <dir>]`: LTspice schematics as netlists,
  with the standard symbols, `.asy` files, net names and directives; lines LoHuWiKa does not run stay as
  comments. New errors E1100 to E1106. New in the crates: module `asc` in `lohuwika-spice`
  ([docs/api/import-asc.md](docs/api/import-asc.md), LoHuWiKa#072). (Y)
- Timing tolerance of communication links (UART, I2C, SPI, USB, CAN, LIN): table with sources
  `library/comm/tolerances.toml`, `lohuwika comm check`, own limits with a reason in
  `[[comm_tolerance]]` of the project file, named in every run and report (`comm_overrides`).
  Engine: `Transient::check_link`, `SimResult::link_violations`; `lohuwika run --strict`. New errors
  E0800 to E0803 ([docs/api/comm-tolerance.md](docs/api/comm-tolerance.md), LoHuWiKa#041). (Y)
- `lohuwika run --steady <signal>|auto` tells when a circuit has settled and repeats its cycle, with the
  period; `--steady-stop` ends the run there. Options `--steady-tol`, `--steady-abstol`,
  `--steady-cycles`, `--steady-extra-cycles`. New codes E0320, E0321, W0320. New in the crates: module
  `pattern`, `Settings::pattern`, `SimResult::pattern`, `RowSink::done`
  ([docs/api/steady.md](docs/api/steady.md), LoHuWiKa#018). (Y)
- Parts of kind `load` without a state machine run: branches with fixed value, curve or formula for
  current, resistance and power, curves from CSV files in every expression, a result column
  `s(<instance>.<branch>)` per branch. `library-test` runs `generic_led_strip` and
  `generic_load_custom`. Docs: [docs/api/library.md](docs/api/library.md#loads-and-curves)
  (LoHuWiKa#011). (Y)
- Part format 0.2: signals with `tau` take `min` and `max`, limits of the low-pass state
  ([library/SPEC.md](library/SPEC.md#94-signals-modelsignals)). `generic_opamp` 0.3.0 uses them: after
  an overdrive the output is linear again within microseconds, before it took up to 100 ms. Results
  change only for circuits that drive it into its output limits (LoHuWiKa#150). (Y)
- DC sweep `.dc <source> <start> <stop> <incr>`, also with two sources, `param <name>` and `temp`:
  one CSV row per value, each point starts from the one before, so hysteresis shows. Measurements
  `.meas dc` with the new function `when`. New errors E1041, E1042, E1043. New in the crates:
  `Circuit::set_source`, `Circuit::sweep_point`, `Simulation::dc`
  ([docs/api/dc-sweep.md](docs/api/dc-sweep.md), LoHuWiKa#064). (Y)
- Signal `i(<instance>.<pin>)`: the current into a pin of a subcircuit or library part, in `.meas`,
  `.check`, `.fft`, `.save`, `--save`, `--report-signals` and the new line `.probe`. No 0 V source
  needed, all other columns stay the same. New errors E0520, E0521, E0522. New in the crates:
  `Circuit::probe_terminals`, `Simulation::add_pin_current`, `pins`
  ([docs/api/measurements.md](docs/api/measurements.md#pin-currents), LoHuWiKa#219). (Y)
- `generic_opamp` 0.2.0: features `slew_limit` (`slew_rate`) and `current_limit` (`i_out_max`), both off
  by default ([docs/api/library.md](docs/api/library.md#operational-amplifier), LoHuWiKa#217). (Y)
- Library parts know the range in which they work: `[[limits]]` in the part file with effect
  (`damage`, `malfunction`), condition and shortest time, and `abs_max_voltage`,
  `abs_min_voltage` and `abs_max_current` of the pins, which were read but not checked until
  now. `lohuwika run` reports a violation as error E1470 and ends with exit code 3, also for
  circuits that ran without a message before; `--ratings warn` gives warning W1470, `off` no
  check. Run report 1.4 and test report 1.1 with the field `limits`. `lohuwika test
  --library <dir>`, `--ratings`. New part `generic_capacitor_electrolytic`; limits in
  `generic_ldo_regulator`, `generic_nmos` and `generic_diode`. New errors E1471, E1472. New in
  the crates: `LimitCheck`, `PartDef::limits`
  ([docs/api/ratings.md](docs/api/ratings.md#limits-a-part-declares), LoHuWiKa#177). (Y)
- `lohuwika run --report html <file>`: one page with result, checks, ratings, curves and netlist, to
  open offline ([docs/api/report.md](docs/api/report.md#html-page)). `--report-signals <list>` chooses
  the curves. New error E1015. New in the crates: `Simulation::signal`, `measure::Signal`
  (LoHuWiKa#071). (Y)
- `.step`, `--mc`, `--wc`: a run starts only when its result fits into the RAM budget, rows are
  written run by run. `-o <dir>/`: one file per run. `--timing`: one record per run and the sum
  ([docs/api/step.md](docs/api/step.md)) (LoHuWiKa#199). (Y)
- `lohuwika run --record checks` writes only the signals of the `.meas` lines, `--window <t1>,<t2>`
  only the rows of a time window; the rest needs no memory. `--format bin` works with `.step`,
  `--mc` and `--wc`. New errors E1071, E1072. New in the crates: `Table::keeping`,
  `Measure::columns`, `Simulation::shown_columns`, `PartView::columns` (LoHuWiKa#195). (Y)
- Part ratings: `vmax=`, `imax=`, `pmax=`, `pavg=` on R, C, L, D, Q, M, V, I and the table
  `[ratings]` of library parts; `lohuwika run` prints every exceeded limit with its worst value
  and time. Option `--ratings warn|strict|off`, `strict` gives exit 3. New errors E1090, E1091.
  Library format 0.2; files with 0.1 stay valid. New in the crates: `Circuit::rate_device`,
  `Circuit::rate_part`, `RatingCheck`, `PartDef::ratings` (LoHuWiKa#070). (Y)
- Transient tests against exact Laplace solutions of nine linear circuits, with a derived error
  bound ([docs/TESTING.md](docs/TESTING.md#exact-solutions), LoHuWiKa#082). (Z)
- `lohuwika calc wire`, `awg`, `shunt`, `ripple`, `decap`: cable cross-section by voltage drop, AWG
  conversion, shunt, ripple of a buck converter, decoupling. New errors E1390, E1391, E1392
  (LoHuWiKa#111). (Y)
- `.fft <signal>`: spectrum of a transient result with THD, SNR, SINAD, SFDR and ENOB, and the same
  figures as `.meas tran <name> thd|snr|sinad|sfdr|enob`. `run --fft-out <file>`: the spectrum as
  CSV ([docs/api/fft.md](docs/api/fft.md)). New errors E1005, E1030, E1031, E1032. New in the
  crates: `lohuwika_math::fft`, `measure::{Fft, Spectrum, Bin}`, `Simulation::ffts`
  (LoHuWiKa#060). (Y)
- `docs/TEST_PAIRS.md`: positive and negative test of every feature, command, option and code,
  checked in every test run (LoHuWiKa#003). (Z)
- `lohuwika layout crossings`: crossings and near-collisions of straight connections between the
  pads, to compare placements. New error E0730 (LoHuWiKa#035). (Y)
- `lohuwika layout dc --ipc-check [--delta-t <K>] [--strict]`: every track width against
  IPC-2221 with the current of the solution. New error E0960, exit 3 with `--strict`
  (LoHuWiKa#068). (Y)
- `.meas tran` with an expression of signals: `integ {v(a,b)*i(v1)}`, also `max`, `min`, `avg`,
  `rms`, `pp`, `find`. New error E0530 (division by zero). New in the crate:
  `measure::Outcome::error` (LoHuWiKa#220). (Y)
- `lohuwika trace stats|compare --html <file>`: the report as one HTML page with tables and bars.
  New in the crate: `lohuwika_trace::html` (LoHuWiKa#075). (Y)
- `lohuwika calc`: design calculators without a netlist (LoHuWiKa#069): `trace-width` and `via`
  (IPC-2221), `divider` (best pair of E12, E24, E96), `rc`, `led`. Values like `4k7`, `100n`.
  `--json`. Errors E1080 to E1082, exit 2 ([docs/api/calc.md](docs/api/calc.md)). (Y)
- `lohuwika run --max-ram <size|auto>`: RAM budget of the results (LoHuWiKa#194), e.g. `512M`,
  `8G`; rows above it go packed to the temporary file, output byte-identical. `auto`
  (default) now keeps 60 % of the free room for results (before: free RAM minus 1 GiB); free
  room also from the memory limits of the Windows job object. One budget for all runs of a
  process (`.step`, `--mc`, `--wc`, `--jobs`). Project file `[simulation] max_ram`. Bad
  value: E1070, exit 2. `--timing`: `ram_budget`, `ram_budget_bytes`, `ram_free_bytes`,
  `spilled_bytes`. Engine: `Settings::max_ram`, `table::ram_budget`, `table::results_in_ram`
  (docs/api/transient.md). (Y)
- `lohuwika run --record none`: pass/fail mode without waveform (LoHuWiKa#196). Each row goes
  to the `.meas` lines and is dropped; peak memory does not grow with the simulated time
  (RC netlist, 2 s at 1 µs: 407 MB to 5 MB). Only the table and the exit code, values with
  the same bits as a normal run; `.step`, `--mc`, `--wc`: only tables and statistics.
  `duty` refused (E1073); `-o` is E1074; `--save`, `--format`, `--digits`, `--thin`,
  `--op-out`, `--cosim`, `--events`, `--power`, `--reuse` are usage errors. Default
  `--record all` unchanged. Engine: `Circuit::run_stream` with `RowSink`;
  `measure::Stream` (docs/api/measurements.md). (Y)
- `lohuwika run --mc <n> [--seed <s>]` and `--wc`: tolerance analysis (LoHuWiKa#063).
  `.tol <element|type> <percent> [dist=uniform|gauss]`, defaults R 1 %, C 10 %, L 20 %.
  Monte Carlo with a seeded generator (same seed, same CSV on every system); worst case
  over all corners up to 1024, else from sensitivities. CSV with the column `run` and one
  column per element value; statistics per measurement (min, max, mean, σ) and the yield of
  the checks, exit 3 below 100 %. Errors E1060 to E1064 (docs/api/tolerance.md). Engine:
  `netlist::tolerances`, `lohuwika_math::random`. (Y)
- `lohuwika run`: parameter step `.step param <name> <start> <stop> <incr>`, `list`, `dec`,
  `oct`, up to 3 nested lines (LoHuWiKa#062). One full run per step; CSV with the columns
  `step` and the stepped parameters first, one measurement table for all steps, a failed
  step gives `step <i>: error <code>` and exit 1. `--jobs <n>` runs n steps at once on one
  core each, default the allowed cores; same output for every n. Errors E1050 to E1053
  (docs/api/step.md). Engine: `netlist::step_sweep`, `netlist::flatten_stepped`. (Y)

### Changed

- `layout dc`, `layout thermal` and `layout scenario` build and solve their equations faster, and the Fourier transform
  of the EMI receiver, noise and harmonic balance keeps its values in the cache. All sums stay in the same order: same
  results to the last bit. The scenario `examples/fuse-cascade/sym.toml` takes 41 s instead of 51 s, the EMI levels of
  a signal of 1 s without a period 21 s instead of 31 s (Windows, 8 cores) (LoHuWiKa#384). (Z)
- Loading a part library parses the text of every part once, not twice. Same parts and messages. `lohuwika run
  --library library` of `examples/rc-lowpass` takes 0.12 s instead of 0.16 s (median of 31, Windows)
  (LoHuWiKa#384). (Z)
- Tests with many runs of one part (limits of the parameters of batteries, motors, sources and controls, fuse curves,
  SPI clock sweeps) use a library with copies of only the parts they need, and compare one run with the shipped
  library. Same runs, checks and limits. No change of the programs (LoHuWiKa#384). (Z)
- Tests: 29 tests over 2 s moved into `speed_medium` (names, content and limits unchanged), so the fast run
  (`--skip speed_medium --skip speed_slow`) leaves them out. No change of the programs. (Z)
- Loading a part library is faster: a pattern of `parts` or `exclude` reads only the folders that can hold a match,
  not the whole library tree once per pattern. Same files in the same order. `lohuwika run --library library` of
  `examples/rc-lowpass` takes 0.18 s instead of 0.46 s (median of 7, Windows) (LoHuWiKa#384). (Z)
- Cleanup after 067 to 340: dead code and duplicated helpers removed in the sidecar, the KiCad import, `route`
  post steps, the library bench check and the libcheck tests. No change in results, messages or files. Bugs
  found by reading: tickets 344 to 356 ([review](docs/reviews/2026-12-28-329-cleanup.md), LoHuWiKa#329). (none)
- Diodes: `nbv` defaults to `n`, as in ngspice, not to 1. Results change only for diodes with `n` != 1 and `bv`
  without `nbv`. `generic_led` sets `nbv = 1` and keeps its results: with `n_ideality` up to 10 the default would
  put its knee below 0 V (LoHuWiKa#222). (Y)
- `lohuwika-libcheck` warns with W0096 about a curve file without a comment line `# Source: <text>`, once per file.
  Libraries still load ([library/SPEC.md](library/SPEC.md#133-csv-format), LoHuWiKa#288). (Z)
- The release build uses no link time optimization: same speed and bytes, tests build in a fraction
  of the time (LoHuWiKa#253). (Z)
- `.step`, `--mc`, `--wc`: runs that differ only in values of R, C and L share one import per job and one
  plan of the solver. Same bytes, shorter runs (LoHuWiKa#198). (Z)
- CSV output of rows from the temporary file needs 8 MiB instead of 64 MiB, same speed (LoHuWiKa#197). (Z)
- `lohuwika run` with `--cache`, `--reuse` or `--format bin`: the checksum of the program costs
  about 5 ms instead of 45 to 70 ms per run (LoHuWiKa#227). (Z)
- Fast mode: amplitude and period of oscillators and resonators measured and tested, within 1 % of
  the normal mode; table and advice on `tmax` in [docs/api/fast-mode.md](docs/api/fast-mode.md)
  (LoHuWiKa#202). (Z)
- Cleanup after 169, 170, 087, 088, 089, 220, 068, 224, 035, 160: no change in results. Faster:
  `layout crossings` with 4000 pads 14.992 s to 0.545 s, `layout dc --ipc-check` with 60 nets
  0.578 s to 0.264 s, `.meas` expressions without a division (LoHuWiKa#248). (Z)
- `lohuwika run --cache`: lookup reads only the head of an entry; blocks are checked once, on
  a hit, while the rows load. Miss with `cache: miss, changed:` line against a 1 GB entry
  1.552 s to 0.068 s; hit unchanged. A file with another key and a damaged block now gives
  the miss line or E1460 instead of W1460 or the damaged-file error (LoHuWiKa#191). (Z)
- Cleanup after 188, 187, 191, 196, 194: one table file dispatch, one counter helper of
  `--timing`, docs, two tests of `--record none`; no behaviour change, suite50 outputs
  byte-identical (LoHuWiKa#209). (Z)
- `lohuwika run --thin` faster, CSV byte-identical: output phase of 2 million rows 0.119 s
  to 0.091 s, and 2.67 s to 1.96 s for a smooth signal. Cleanup after 204 to 207, 186, 190,
  185, 189: one helper of the solver team, docs, a test helper only on Unix; no behaviour
  change (LoHuWiKa#208). (Z)
- `lohuwika run --threads auto`: runs of fewer than 1000 steps at the largest step stay on one
  core; before, planning the cores and the trial made `opamp_s3` 0.91 times as fast as
  `--threads 1`. With `auto` the run is now never slower than with one thread on suite50
  and on an RC chain of 2000 sections (LoHuWiKa#193). (Z)

- `lohuwika run`: one run on several cores (LoHuWiKa#008). Device evaluation and the
  factor of the matrix are shared in independent blocks; the output is bit for bit the same
  for every core count. `--threads <n|auto>` now also limits the solver, `threads` in
  section `[simulation]` of the project file sets the default; `--timing` and stats give
  `threads`, the cores really used. Small runs (`N_PAR`) and runs without independent blocks
  stay on one core; `auto` tries both at the start and keeps the faster. Long suite50
  circuits: op-amp chains 1.9 to 2.1 times faster, `diode_l3` 1.4, `lc_l3` 1.4; the rest
  within the noise of the measurement (docs/api/timing.md). Engine: `Settings::threads`, `SimResult::threads`. (Y)
- `lohuwika run`: circuits with library parts run on the compiled solver; before, every
  one of them fell back to the general solver (`fallback`: `operating point retries`).
  50 library capacitors: 4.5 times faster. Same values within the limit of LoHuWiKa#163 R3
  (LoHuWiKa#163, part 1). (Y)
- `lohuwika run`: library `switch` and `comparator` on the compiled solver (before:
  `fallback` `driven source or settling switch`). 50 switches 2.9 to 3.8 times faster,
  50 comparators 2.2 times (LoHuWiKa#163, part 2). (Y)
- `lohuwika run`: BJTs with Early effect (library `generic_npn`, `generic_pnp`) on the
  compiled solver (before: `fallback` `Early effect`). 50 library NPN stages 4.9 times
  faster (LoHuWiKa#163, part 3). (Y)
- Engine (Rust API): fitted LED strands (`Circuit::led_strand`) and their probed currents
  on the compiled solver (before: `fallback` `gate driver or LED strand`). 50 strands 3.3
  times faster (LoHuWiKa#163, part 4). (Y)
- Engine (Rust API): saturating inductors (`Circuit::saturable_inductor`) on the compiled
  solver, with the same notice above the table (before: `fallback` `saturating inductor`).
  50 inductors 6.2 times faster (LoHuWiKa#163, part 5). (Y)
- `lohuwika run`: `.options method=euler` on the compiled solver (before: `fallback`
  `integration method`); 3 to 4.7 times faster on suite circuits (LoHuWiKa#163, part 6).
  (Y)
- `lohuwika run`: formulas that compare `time` with a value (breakpoints) on the compiled
  solver (before: `fallback` `breakpoints`) (LoHuWiKa#163, part 7). (Y)
- Engine (Rust API): gate drivers (`Circuit::gate_driver`) on the compiled solver (before:
  `fallback` `gate driver`). 50 drivers 3.1 times faster (LoHuWiKa#163, part 8). (Y)
- Cleanup after 162, 168, 179 to 182: shared helpers of both solvers, one error helper of
  the CLI, test helpers; one test added; no behaviour change, outputs byte-identical
  (LoHuWiKa#183). (Z)
- `lohuwika run` faster, CSV byte-identical: with `-o` the CSV is written during the
  run in a temporary file next to the target (renamed at the end; a failed run
  leaves no file and keeps an old one), junction charges kept between steps, MNA
  matrix as a list of its entries. New options `--threads <n|auto>` (writer
  threads, result the same for any n) and `--timing` (phase times as JSON,
  docs/api/timing.md). Benchmark `scripts/bench/suite50` with README
  (LoHuWiKa#161). (Y)
- `lohuwika layout field`: areas of `[[dc_source]]` and `[[dc_sink]]` are in the new
  list `results.areas` with the same fields; `results.pads` holds pads only.
  Programs that read areas from `pads` must change (LoHuWiKa#091). (Y)
- `generic_opamp` limits its output after the dominant pole, not before it: right
  gain and phase in a transient (before: at most about 0.2 V/ms at +-5 V), slow
  recovery after overdrive, see the part description. New reference test
  `closed_loop_gain_10` (LoHuWiKa#010). (Z)
- Protocol draft: new code `P0014` `endpoint error: <endpoint code>: <message>`;
  the endpoint reports its own error (example lohuwika-emu `EMU012`) with `bye`
  in every state, instead of closing without `bye`. Engine rule: never
  `advance` with `until` = `t_acc` (still `P0010`). Examples 11.6 and 11.7,
  checked by test `protocol_endpoint_error`. Draft version stays 0
  (LoHuWiKa#043). (Z)
- Cleanup after 157, 158, 159, 106, 161: power notices, solver fallback and lost
  co-simulation inputs tidied, 3 tests added, no behaviour change; bugs found: 175,
  176 (LoHuWiKa#174). (Z)
- Cleanup after 091, 149, 151, 153, 154: co-simulation loop and its tests tidied, no
  behaviour change; bugs found: 156 to 158 (LoHuWiKa#155). (Z)
- Cleanup after 058, 144 to 147: co-simulation loop and PWM segments tidied,
  no behaviour change; bug found: 154 (LoHuWiKa#152). (Z)
- Cleanup after 029, 043, 057, 138, 139, 141, 142: co-simulation loop and
  session, stepwise errors and test helpers tidied, no behaviour change,
  outputs byte-identical; bugs found: 144 to 148 (LoHuWiKa#143). (Z)
- Cleanup after 117 to 119, 124, 125, 127 to 129: transient loop and drift defaults tidied, no behaviour change, outputs byte-identical (LoHuWiKa#134). (Z)
- README and Getting started name the build needs per system: Windows
  toolchain `stable-x86_64-pc-windows-msvc` with the Build Tools workload
  "Desktop development with C++", GNU toolchain not supported, ARM64 not
  tested; check commands for PowerShell and `sh` (LoHuWiKa#122). (Z)
- `lohuwika mech modal` about 35 % and `lohuwika route` about 20 % less CPU time:
  eigen solver without bounds checks and per-iteration allocations, A*
  estimate only for improving steps; output byte-identical (LoHuWiKa#116). (Z)
- Protocol draft: after an early stop, `uart` inputs are discarded per byte
  (start bit after `t_e`) and the engine resends the remaining bytes as a new
  `uart` message; example 11.5, checked by test `protocol_uart`. No wire
  change, matches lohuwika-emu (LoHuWiKa#123). (Z)
- One version source: `Cargo.toml` `0.1.0-dev` on `dev`; `lohuwika --version`, `--version --json` and the run report `lohuwika` field all show it (dev builds no longer report `0.1.0` in JSON). A release changes only `Cargo.toml`. (Z)
- E1040 says `largest update <r>` instead of `last residual <r>`: the number
  is the largest scaled Newton update, not the KCL residual (LoHuWiKa#095). (Z)
- Website licence page: lohuwika-eda `GPL-3.0-or-later`; full Commons Clause
  sentence; "not for resale" only for simulator and Studio (LoHuWiKa#095). (Z)
- Engine, SPICE import, CLI and library validator rewritten in Rust. The C++
  engine and validator are removed. (X)
- Engine: no `n x n` matrix copies and no allocations per time step in the
  linear solver and the transient loop; results bit-identical, 2 to 25 % fewer
  instructions (LoHuWiKa#007). (Z)
- Engine: own sparse LU as default linear solver for circuits with `n >= 8`
  and density `<= 0.2` (`LinearBackend::Auto`), dense LU otherwise and as
  fallback; `Klu` always uses it. 40 to 68 % fewer instructions for larger
  circuits (LoHuWiKa#006). (Y)
- Engine and SPICE expressions compute `exp`, `ln`, `ln_1p`, `powf`, `powi`,
  `sin`, `cos`, `atan`, `tanh`, `sinh`, `cosh`, `cbrt` with `lohuwika-math`:
  same result bits on Windows and Linux. Results can differ from before in
  the last bits. New golden data from the C++ engine (`759ab38`) with the same
  maths; the golden test passes all 73 cases on Linux again and the Linux list
  of LoHuWiKa#044 is removed. `clippy.toml` forbids the `std` functions
  (LoHuWiKa#009, TC-009-1, TC-009-2). (Y)
- Cleanup of 120 to 132, no behaviour change; bugs in tickets 138, 139 (LoHuWiKa#133). (Z)

### Fixed

- `lohuwika layout field --freq` and `peec`, found by an independent review. Hotspots: tracks that overlap without a common end point are one
  track (a slot under the joint was missed); only the clearance of a pad or via on the reference layer hides a gap; no false `return path`
  over a full plane for the legs of a meander, for a ground track beside its plane and over copper without a port (warning); a return via
  at exactly 1 mm counts. `peec`: an order above the number of independent currents is E1142 (the model got worse, up to 4 dB); two names of
  one copper node are one pin; `--fmax` from 1e-3 to 1e15 Hz ([docs/api/layout.md](docs/api/layout.md), LoHuWiKa#414). (Z)
- `lohuwika live`: the 300 ms in which a changed board must stay the same count from the end of the look that found the change. Before, they
  were too short by the time the program took to read the file (LoHuWiKa#412). (Z)
- `[parasitics] capacitance = "full"`: a track whose net is not in the netlist, or is a coil, was skipped as if it were air. Now it is copper
  at 0 V, as planes are, and shields what lies behind it. A piece of a track without an own cell on the grid belongs to the nearest cell
  (LoHuWiKa#411). (Z)
- `pcb_move_item` and `pcb_place_footprint` with an angle that is no multiple of 90 degrees: rectangles of the footprint (courtyard, outline on
  `F.Fab`) were moved and turned twice and lay beside the part. Seen with a real KiCad 10.0.8 (LoHuWiKa#334). (Z)
- `lohuwika robust`: `open` and `short` of an inductor in a `K` line are simulated; the coupling stays. Before, every such fault counted as
  a break with E1452 ([docs/api/robust.md](docs/api/robust.md), LoHuWiKa#404). (Z)
- The charge of a pulse that is much shorter than the largest step is right: up to 6 % too small before (2 ns with a largest step of 1 s), below 0.1 %
  now. The 50 circuits of the speed test give the same bytes ([docs/api/transient.md](docs/api/transient.md#corners-of-sources), LoHuWiKa#403). (Z)
- Short edges and pulses late in a long run were passed over without a warning, for example a pulse of 3 ns after an hour. With
  `linexact=1` the wave behind such an edge was wrong. Runs without such corners give the same results as before
  ([docs/api/transient.md](docs/api/transient.md#corners-of-sources), LoHuWiKa#400). (Z)
- Pulses and `wifi` sources without a rise time, from the Rust interface: the value at the start of a period could be that before the jump
  (LoHuWiKa#401). (Z)
- Versions with a malformed prerelease (`1.0.0-rc.01`, `1.0.0-rc..1`) give E0014 now, as SemVer 2.0.0 says (LoHuWiKa#402). (Z)
- PULSE sources: the corners after the end of a period could be skipped (rounding). With a largest step above the pulse width single
  pulses were too small, without a warning: 190 of 500 in the example of the ticket, mean value 0.0916 V instead of 0.1 V. Changed runs:
  periodic pulses with a largest step above the pulse width ([docs/api/transient.md](docs/api/transient.md#corners-of-sources), LoHuWiKa#393). (Z)
- `lohuwika layout scenario`: a fuse at or above its melting point at the start is blown at t = 0; before, the run ended in E0902 or
  E0910 (LoHuWiKa#397). (Z)
- Versions of libraries: `1.0.0-rc.10` is higher than `1.0.0-rc.2` (SemVer 2.0.0, section 11). `library/SPEC.md` says that `^0.2.0` does
  not accept `0.3.0`, as the program did before (LoHuWiKa#394). (Z)
- `lohuwika calc`: 4 significant digits also from 10000 to 999999 without a prefix: `1.235e4 mm` instead of `12346 mm` (LoHuWiKa#395). (Z)
- A run with nodes that only inductors join to ground (an LED strip at the end of a line) could go back to steps below 1 % of
  the maximum step each time it had left them. A short at the end of such a line: 1.6 s and 49 MB instead of 31 s and 1.7 GB.
  The 50 circuits of the speed test give the same bytes (LoHuWiKa#389). (Z)
- `generic_led_strip`: `v_nominal` not above `v_knee` stops before the run with E1472 (limit `v_knee_below_v_nominal`); before, the
  strip gave current back to the supply, or divided by 0. Accepted values give the same results (LoHuWiKa#385). (Z)
- `generic_motor_dc +brush_drop`: the current out of pin `b` is the current into pin `a`; before, up to 0.9 mA of 0.2 A were missing with a
  large `l_winding`. Voltage and current of the brushes keep their curve; without `+brush_drop` nothing changes (LoHuWiKa#387). (Z)
- `generic_motor_dc` and `generic_motor_bldc_3ph` with `+speed_input`: a speed that is there at time 0 with `uic` gives a large
  `torque_shaft` in one step only; before, `torque_shaft` and `p_shaft` changed their sign in every step until the end of the run (DC motor at
  100 rad/s: 15.8 kN m instead of -0.0549 N m). Runs with `+speed_input` have about 20 more rows after time 0; without it nothing changes
  (LoHuWiKa#386). (Z)
- `generic_servo_hobby`: parameters with more power at the shaft than from the supply stop before the run with E1472 (limit
  `supply_power_covers_t_stall_times_speed_max`): `v_min_operate * (i_move_max + i_stall)` must not be below `t_stall * speed_max`.
  Before, such a servo ran with a negative `p_loss`. Accepted values give the same results (LoHuWiKa#388). (Z)
- Coupled windings saturate: `l_vs_current` of a `coupled` part counts in `.tran`, `--shoot`, `.ac`, `.loop`, `.noise`, `.pz` and `.hb`; the
  warning "coupled inductances are constant" is gone. Each winding has a leakage flux, both have one common flux, so no
  coupling from -1 to 1 makes energy ([docs/parts/inductors.md](docs/parts/inductors.md#coupled-windings-that-saturate)). Rust:
  `Circuit::couple_saturating`. Parts without a table give the same results as before (LoHuWiKa#328). (Z)
- `lohuwika route`: pads of one net whose vias would be closer than the hole to hole distance get vias with that distance; before, the net stayed
  unrouted (LoHuWiKa#382). (Z)
- `lohuwika-mcp`: `create_part` made QFN packages with many pins on a small body, for example `QFN-24_3x3mm_P0.4mm`, with pads that touch at
  the corners. Now 0.15 mm stay free. A QFP or QFN that is not square is refused (E1433), a drill has to be smaller than both sides of its
  pad, a `circle` is round, E1434 also counts for `[[fuse.curve]]`, own pads are not called IPC-7351, ids of more than 100 characters work, a
  symbol library that is a link stays one. A sheet that `run_erc` cannot read is no longer an "image" (LoHuWiKa#380). (Z)
- `lohuwika session`: a `pulse` without a width or a period no longer falls at the end time of `.tran`; `load` names random sources, whose
  values end there, and the notices of the import. No answer to a wrong request without `id`. An id of a snapshot is never used again. A `stop`
  with wrong `params` ends nothing. `restore` without `id` is -32602. Notices of a failed `advance` come with the next one. Rust:
  after a failed `Transient::advance_to` a target before the last accepted step is E0350, and targets after 128 s are hit exactly; new
  `ImportOptions::open_end` (LoHuWiKa#381). (Z)
- `lohuwika-mcp`: when the system cannot tell whether `lohuwika import` ended, that program is killed too; before, it went on running
  (LoHuWiKa#378). (Z)
- `lohuwika-mcp`: `run_erc` leaves the project as it is. `kicad-cli` wrote the project's `.kicad_prl` (visible layers, selection
  filter) with default values. A sheet file that is missing or cut is an error now, not a sheet that is left out (LoHuWiKa#377). (Z)
- `lohuwika-mcp`: Ctrl+C while a tool waits for `lohuwika import` or `kicad-cli` ends that program too and removes its temporary folder; before, both
  stayed (LoHuWiKa#375). (Z)
- `lohuwika layout dc` and `layout coil`: a board thickness that is not above 0 counts as 1.6 mm, as in `layout thermal`; before, E0902 with
  `residual NaN`. `layout thermal`: a count of images or states too large for a number gives E0903; before, it wrapped to 0
  (LoHuWiKa#372). (Z)
- `.hb` takes delayed `wifi` and `rfam` sources; before, the check of the steady state ended with E1157. `SIN` without a frequency gives E1153 and names
  the reason. Tables of a part that harmonic balance does not use (ferrite bead, `l_vs_current` of coupled windings) give a warning
  ([docs/api/hb.md](docs/api/hb.md#limits), LoHuWiKa#370). (Z)
- A library part with `[fuse]` whose `rating_a` (or another parameter of the fuse) has the type `enum` or `string` is refused with E0005;
  before, the index of the choice counted as the rating. `.stim ... pwl file=` reads tables of `lohuwika layout thermal --csv` with
  a comma in a pad number, also `col="T(U1.1,2)"` ([docs/api/layout.md](docs/api/layout.md), LoHuWiKa#371). (Z)
- `.step dec` and `.step oct` with very many points give E1050 at once; before, the program computed the factor of a step for minutes. A tiny
  range with up to 4e9 points ends at once too. Values of sweeps with up to 3e6 points per decade keep their bits (LoHuWiKa#368). (Z)
- `lohuwika run` with `--mc`, `--wc` or a `.step` line refuses `--ac-format`, `--noise-detail` and `--strict` with exit code 2. Before, they were
  ignored without a message ([docs/api/step.md](docs/api/step.md), LoHuWiKa#367). (Z)
- `lohuwika live --mc --library`: `.tol` takes parameters of library parts, as `run --mc` does; before, it ended with E1062. Warnings
  about the netlist come once at the start ([docs/api/live.md](docs/api/live.md#when-it-runs), LoHuWiKa#366). (Z)
- `lohuwika import asc`: `.hb`, `K` lines with two inductors and `F` lines are copied; before, they became comments, so the
  coupling of a transformer was lost. `.dc` with `list`, `dec` or `oct` becomes a comment with a warning; before, `run` stopped at it.
  A coupling of 1 or more stays a comment, because `run` refuses it. `.meas` lines next to `.hb` become comments
  ([docs/api/import-asc.md](docs/api/import-asc.md#directives), LoHuWiKa#369). (Z)
- Example `examples/esp32-demo`: the button step comes at 58 ms and the run ends at 80 ms, 10 ms later than before. The firmware
  starts at 53 ms in the current lohuwika-emu (emu#052, emu#053). Measured values and limits are unchanged (LoHuWiKa#332). (Z)
- `lohuwika import kicad`: a `<project>.lohuwika.toml` that is there but cannot be read is an error (E1498); before, its
  `[kicad.parts]` were left out without a message. W1490 names each pin and pad once, in natural order
  (LoHuWiKa#348). (Z)
- `lohuwika-mcp serve` on Windows: a state folder with explicit access entries of other accounts (also a new folder, below
  some folders) stopped the start with `unsafe state folder <dir>: 3 access entries instead of 1`. These entries are
  removed now; the check stays: exactly one entry, the current user (LoHuWiKa#342). (Z)
- `.pz ... zer` on a circuit without a unique solution gives E1183 like `pz` and `pol`; before, it gave E1184 "the input
  has no influence" (LoHuWiKa#344). (Z)
- `lohuwika run` without `.tran`: `--reuse` is the documented error (exit 1), and `--fast`, `--max-step`, `--max-steps`,
  `--format bin` and `--thin` are usage errors; before, they were ignored without a message. `--cache` gives a notice.
  `lohuwika fit --write-params` with a name that cannot be written stops before the fit instead of after it
  ([docs/api/transient.md](docs/api/transient.md#options-that-need-tran), LoHuWiKa#323). (Z)
- `lohuwika route --zone-vias`: a second run knows its own vias at the outer places too, so it adds nothing
  ([docs/api/route.md](docs/api/route.md), LoHuWiKa#349). (Z)
- `lohuwika robust`: a netlist with `.step` is an error (exit 1). Before, only the value of the `.param` line ran and the
  report could say `pass` although a step was outside of its limits ([docs/api/robust.md](docs/api/robust.md),
  LoHuWiKa#324). (Z)
- `lohuwika run --period-cache --progress=json` with the general solver: the progress lines say `enabled: true` with counts of 0,
  as the result does; before, they said `enabled: false` (LoHuWiKa#345). (Z)
- `lohuwika import asc`: `.noise V(...) <source> dec|oct|lin` and `.pz` stay lines; before, they became comments. `.loop`
  and `.stim` stay too. In a sheet with only `.noise` or `.pz`, `.meas` lines become comments, because `lohuwika run` has
  none for them ([docs/api/import-asc.md](docs/api/import-asc.md#directives), LoHuWiKa#326). (Z)
- `lohuwika-mcp` sends KiCad requests, with the token of KiCad, only to a program of the current user. The check runs on the
  connected socket (Windows: pipe) before the first byte, also for `--kicad-socket` and `KICAD_API_SOCKET`. `lib_id` with
  `/`, `\`, `..` or a second `:` is refused, so a footprint cannot come from outside of its library folder
  ([docs/api/mcp.md](docs/api/mcp.md#kicad-ipc), LoHuWiKa#351). (Z)
- `.loop`: right margins also with few `.ac` points or a sharp resonance between them; the phase is followed with at least
  10 points per decade. Before, a phase that turned by more than 180 degrees between two points gave a wrong margin.
  `.noise`: a gain that is only rounding counts as no gain (`inf` and the notice) instead of an `inoise` like 2e14
  ([docs/api/loop-gain.md](docs/api/loop-gain.md#output), [docs/api/noise-analysis.md](docs/api/noise-analysis.md#output),
  LoHuWiKa#327). (Z)
- `.ac`, `.loop` and `.noise` of a part with bead tables and `l_vs_current` give the warning `l_vs_current of part '<id>' has
  no effect: the bead tables of the part count`; before, nothing said so ([library/SPEC.md](library/SPEC.md),
  LoHuWiKa#346). (Z)
- `lohuwika-mcp` footprint lookup: the path in `footprint '<lib_id>' not found: no file <path>` has the separators of
  the system; on Windows it mixed `\` and the `/` of the `fp-lib-table` URI (LoHuWiKa#343, TC-343-1). (Z)
- `lohuwika-mcp confirm` and `pending` without `--state-dir` ignore the state folders that a crash left behind. A relative
  `KICAD_CLI` works. An error while waiting for `kicad-cli` is no longer called a timeout, and an error while writing the
  config for the check names the file ([docs/api/mcp.md](docs/api/mcp.md), LoHuWiKa#352). (Z)
- Test `lohuwika-cli` `examples::examples_run` could fail at random for `examples/esp32-demo`: the port for "no
  endpoint" was released before the run, and another socket could listen on it. It stays bound without listening
  now (`support::closed_port`, LoHuWiKa#341, TC-341-1). (Z)
- Library `lohuwika-core`: the exact solver for linear circuits refuses invalid settings with `invalid solver settings` like
  the other solvers, also an infinite `stop` or `max_step`; before, it ran with them (LoHuWiKa#347). (Z)
- New test `kicad_cli::tests::scripts_start_while_other_threads_spawn` (`lohuwika-mcp`): 50 scripts written and
  started while 4 threads start programs. It fails with `Text file busy (os error 26)` before TC-022-2 and passes
  after it, so the random ETXTBSY of `timeout_kills_the_whole_group` stays fixed (LoHuWiKa#340). The server
  starts no file it wrote. (Z)
- `lohuwika run <folder>.lohuwika.toml` without a project file inside says so (E1303) instead of ending with exit 1 and no
  text. `lohuwika test` with a `.step` of an unknown parameter gives E1051 like `lohuwika run`
  ([docs/api/test.md](docs/api/test.md), LoHuWiKa#353). (Z)
- Tests of `lohuwika-libcheck` for charge elements (`tests/charge.rs`) pass on Windows: they compare the console
  text with `\n` line ends; the tool writes `\r\n` there on purpose (TC-339-1, LoHuWiKa#339). The program is
  unchanged. (Z)
- `lohuwika layout hf`: E0901 names the key that counts there, `peec_grid_mm`, instead of `grid_mm`
  ([docs/api/layout.md](docs/api/layout.md), LoHuWiKa#350). (Z)
- Test `lohuwika-mcp` `mcp_http::c2_other_addresses_are_refused_before_any_socket` failed at random with
  `AddrInUse`: it bound a free port twice. It holds the first listener now (LoHuWiKa#338, TC-338-1). The server
  binds once and has no such race. (Z)
- `lohuwika-libcheck`: an `expect` file with a wrong cell and bytes that are not UTF-8 gives only the message of the cell, as a
  `drive` file does; before, a second message about UTF-8 followed (LoHuWiKa#354). (Z)
- Tests of `lohuwika check-project` (`project_sidecar.rs`) pass on Windows: the test helper now removes the scratch
  folder also in its JSON escaped form and with `/` (TC-337-1). The program output is unchanged; `docs/api/project.md`
  states how messages name the project file and stimulus files (LoHuWiKa#337). (Z)
- `lohuwika run`: a diode with `rs` and `cjo` behind a capacitor with `uic` gave 2e10 V with exit code 0, without `R14`
  of the netlist `MNA singular or ill-conditioned matrix`. An extrapolated Newton start past the exponential law of a
  diode (exponent above 100) is dropped: the step starts again from the last point with backward Euler, as after an
  event, in both solvers (LoHuWiKa#330). (Z)
- `lohuwika import asc`: `.temp` with one number or one `{expression}` stays a line, so the netlist runs at the temperature of
  the schematic; before, it became a comment and the run was at 27 degC. A list of temperatures is still a comment with a
  warning ([docs/api/import-asc.md](docs/api/import-asc.md), LoHuWiKa#357, TC-357-1). (Z)
- `lohuwika-libcheck check`: tests of parts that checked nothing or could only fail are errors. In `[[tests.expect]]`, a unit
  that does not fit the probe or the sweep is E0031 (`V(p, n)` with `"5 A"` passed before), and an empty `expect` is
  E0005. `min` above `max` is E0034, a sweep downwards or with more than 100000 steps is E0206 as in `library-test`, `at`
  behind the last point of a sweep is E0112, a value in `params` outside of `min`/`max` of the parameter is E0033
  ([library/SPEC.md](library/SPEC.md#14-reference-tests), LoHuWiKa#319). (Z)
- `l_vs_current` of a library part has an effect in a netlist: in a transient the inductance follows the table, in
  `.ac`, `.loop`, `.noise` and `.pz` it is that at the operating point. `inductance` of the instance is the value at 0 A and scales
  the table. The tables of a ferrite bead give its impedance in `.ac`, `.loop` and `.noise`. Both were ignored
  without a message. Results of circuits with these parts change: `generic_inductor_gapped_ferrite` at 1 V has 5.858 A
  after 50 us, not 5 A. New warnings where a table has no effect: bead tables in a transient and in `.pz`, `l_vs_current`
  of coupled windings. New in the crates: `Circuit::saturate`, `Circuit::ferrite_bead`, `Linear::notices`,
  `Linear::pole_zero_notices`, `PartDef::inductor`
  ([docs/parts/inductors.md](docs/parts/inductors.md), LoHuWiKa#316). (Z)
- `lohuwika layout`: a `[[group]]` name with `..`, `/`, `\`, `:` or another character that a file name cannot hold is E0705, as
  are two groups whose names differ only in case. Before, `--save-baseline` could replace a `.json` file outside of
  `.lohuwika-layout`. `--save-baseline` and `--compare` with the baseline of another board in the same folder stop with the
  new error E0709; before, the baseline was replaced or two different boards were compared without a message
  ([docs/api/layout.md](docs/api/layout.md#baseline---save-baseline---compare), LoHuWiKa#306). (Z)
- `lohuwika layout stray`: `generic_inductor_coupled` 0.1.1 has `l_vs_current` (assumed round values), so the field of its air gap
  counts; before, its voltage was about 100 times too small. A part with an air gap but without `gap_position`, `gap_width_mm`
  or `l_vs_current` gives a warning that names the key. `stray` and `loops` with `--sim`: a current without a slope
  (no row, one row, a value that is not finite) is E0712 with the column; before, the result was 0
  ([docs/api/layout.md](docs/api/layout.md#tool-stray-stray-field-of-inductors-lohuwika110), LoHuWiKa#307). (Z)
- `.ac`: the table has a value for a net that a library part shorts to ground: 0, in dB `-inf`. Before, the value was
  missing and all later columns stood under the wrong name, for example those of `generic_motor_dc` and of the batteries
  ([docs/api/ac-analysis.md](docs/api/ac-analysis.md#output), LoHuWiKa#311). (Z)
- Part libraries: `when_disabled = "short"` of an element with `part` and `nodes` as a table connects the two nodes when the
  feature is off. Before, the nodes stayed open without a message, and a part with 3 pins gave no error E0042
  ([library/SPEC.md](library/SPEC.md#8-features), LoHuWiKa#308). (Z)
- `generic_servo_hobby` 0.1.1: an `angle_start` above `angle_range` stops the run with E1472, as the other pairs that do not fit
  each other; before, the servo started outside of its range ([docs/parts/servo.md](docs/parts/servo.md), LoHuWiKa#310). (Z)
- `--record checks`, `on-fail`, `pre-post`, `--window`, `.step`, `--mc` and `--wc` with library parts: the rows go to the
  measurements one by one and the rest needs no RAM, as without library parts; before, every library part kept all rows. Only
  parts with `[[power_states]]` still do. The notice of `--record none` about power states comes only with such parts.
  `--record checks` has a column with 0 for a measured net that a part shorts to ground
  ([docs/api/table-file.md](docs/api/table-file.md), LoHuWiKa#321). (Z)
- `--record pre-post` with `.step`, `--mc` and `--wc`: a net that a library part shorts to ground (`v(x1.t_rise)` of
  `generic_motor_dc`) is 0; before, its column had the time. `Table::keeping` of `lohuwika_core` treats a later column 0 the
  same way ([docs/api/table-file.md](docs/api/table-file.md#only-failed-runs), LoHuWiKa#314). (Z)
- Part libraries: two libraries with the same part but other data files (curves, measurements) are a conflict, E0123 with
  the names of the files, in `run`, `test`, `library-test`, `check` and `merge`. Before, the part counted as identical and
  the data of the first library was used, so the order of `--library` changed the result. A data file that is not UTF-8
  is E0091, also when only a comment has such a byte. `lohuwika-libcheck merge` never replaces a file of a source library,
  also not with `--force`, and copies data files byte for byte
  ([library/docs/MERGING.md](library/docs/MERGING.md#rules-in-short), LoHuWiKa#315). (Z)
- `lohuwika test`: a netlist with `.step` is an error with file and line (status `error`, exit 1). Before, only the value
  of the `.param` line ran and the test could pass although a step was outside of its limits. Checks over all steps:
  `lohuwika run` with `.check` ([docs/api/test.md](docs/api/test.md#errors), LoHuWiKa#317). (Z)
- `[[limits]]` of a library part: a value or a limit that is not a number, such as `sqrt(0 - V(p, n))`, is a violation
  (E1470, exit 3) with instance, limit and time. Before, `lohuwika run` ended with exit 0 and `lohuwika test` passed.
  In the JSON reports such a `worst` or `limit` is `null`
  ([docs/api/ratings.md](docs/api/ratings.md#limits-a-part-declares), LoHuWiKa#318). (Z)
- `lohuwika mech modal --png-dir`: an image never replaces the board, the config or the file of `--json`. Such a call
  is a usage error (exit 2) and writes nothing. All commands now also see that two outputs are one file in a folder
  that is not there yet ([docs/api/mech.md](docs/api/mech.md#exit-codes-and-errors), LoHuWiKa#320). (Z)
- `lohuwika-libcheck merge` writes only inside of the directory of `-o` and replaces a file there only with `--force`;
  before, a part with `..` in its path replaced files elsewhere, and part files in the output directory were replaced
  without a question. A part from outside of its library gets the place `<library>/external/<part id>/`
  ([library/docs/MERGING.md](library/docs/MERGING.md#merging-into-one-directory), LoHuWiKa#293). (Z)
- Part libraries: errors that `lohuwika-libcheck` and the start of a run did not see. `params` of an element with `part`:
  a list, a table or `true` for a number (E0006; before they counted as 0 or 1) and a wrong unit (E0031; before it was
  ignored). `I()` of such an element (E0040; before the run stopped with E0209). `[power]` with the same pin twice
  (E0042). `[[tests.elements]]` with a value of the wrong type (E0006). A cycle of features gives one message, no second
  one for a feature that only leads to it ([library/SPEC.md](library/SPEC.md#93-elements-modelelements), LoHuWiKa#309). (Z)
- Part libraries: `params` of an element with `part` take a word for an `enum` or `string` parameter (`mode = "fast"`), as an
  `X` line does. Before, that was E0032. `lohuwika-libcheck` reports a word that is not in `choices` (E0007) and a fixed number
  outside of `min` and `max` (E0033); before, only the run did
  ([library/SPEC.md](library/SPEC.md#93-elements-modelelements), LoHuWiKa#312). (Z)
- Part libraries: `nan`, `inf` and numbers that are too large (`"1e999 V"`, `"1e308 kV"`) are errors with file and line
  (E0033; E0080 in an expression, E0091 and E0263 in data files). Before, `[[limits]]` with `max = nan` never reported
  E1470, and other such values stopped the run without a hint at the part
  ([library/SPEC.md](library/SPEC.md#52-quantity-strings), LoHuWiKa#294). (Z)
- `lohuwika-libcheck`: braces around a key that is always an expression, as in `expr = "{V(a, b) / 1k}"`, are the error
  E0080 with file, line and column. Before, the check accepted them and `lohuwika` stopped with E0209 "operand expected"
  ([library/SPEC.md](library/SPEC.md#51-value-forms), LoHuWiKa#295). (Z)
- `generic_power_monitor_20bit_spi`: the capacitance of the bus at `sdo` or `alert` no longer ends the run with E1470.
  The 10 mA limits count only from 1 µs on (LoHuWiKa#297). (Z)
- `lohuwika-libcheck explain` and `codes` know the codes of stimuli and measurement files, E0260 to E0273; before,
  `explain E0267` said "unknown code" ([library/docs/ERRORS.md](library/docs/ERRORS.md), LoHuWiKa#296). (Z)
- `lohuwika test`: `run.stop` now replaces the `.tran` stop time before the netlist is built, so a test gives the same
  table as `lohuwika run` with that stop time. Before, `telegraph` stopped switching at the `.tran` stop, and the default
  width and period of `pulse`, the default frequency of `sin` and the largest step came from it. A `.tran` tstart or a
  `.meas` or `.fft` window that does not fit `run.stop` is now the error of `lohuwika run`
  ([docs/api/test.md](docs/api/test.md), LoHuWiKa#291). (Z)
- Library tests: a measurement file whose first column does not fit the analysis is the error E0273 of
  `lohuwika-libcheck check` and `lohuwika library-test`. Before, a test with `analysis = "dc"` compared the time in
  seconds with the swept value and could pass. The first column is the swept value for `dc` (`v[mV]`, `i[A]`), the time
  for `tran`; `time[us]` is a time column too, also for `.stim`. New in the crate `lohuwika-libformat`:
  `measurement::parse_axis`, `measurement::Axis` ([library/SPEC.md](library/SPEC.md#14-reference-tests),
  LoHuWiKa#292). (Z)
- `.ac`: `time` in expressions is just after 0 instead of 0, so parts with `time > 0 ? ... : ...` have the model of
  the running circuit. Before, the angle of `generic_motor_dc`, the state of charge of the batteries and the speed of
  `generic_wind_turbine` stood still without a message
  ([docs/api/ac-analysis.md](docs/api/ac-analysis.md#time), LoHuWiKa#301). (Z)
- `.ac`: a source line with two `ac` values takes the last one, as with `dc`; before, it took their sum
  ([docs/api/ac-analysis.md](docs/api/ac-analysis.md), LoHuWiKa#302). (Z)
- `lohuwika robust` refuses a netlist with `.ac` or `.dc`, or with `.op` alone, with the new error E1316. Before, it ran
  a transient, evaluated `.meas ac` and `.meas dc` on it and could pass a netlist that fails in `lohuwika run`
  ([docs/api/robust.md](docs/api/robust.md), LoHuWiKa#300). (Z)
- `lohuwika import asc` keeps `.ac dec|oct|lin`, and `.meas ac` as far as `lohuwika run` reads it; before, both became
  a comment ([docs/api/import-asc.md](docs/api/import-asc.md#directives), LoHuWiKa#303). (Z)
- `lohuwika run --max-ram` with several jobs on Linux: the memory of written results goes back to the system. Before,
  the process could hold up to 28 MiB more than the budget in the measured runs, more with more runs
  ([docs/api/step.md](docs/api/step.md#ram-budget), LoHuWiKa#305). (Z)
- `lohuwika run --shoot`: every column of the first row belongs to the steady state now. Currents of voltage sources,
  nodes without a capacitance and part signals had values of an earlier iteration there, so `.check` and
  `--ratings strict` could fail wrongly. All later rows keep their bits (LoHuWiKa#299). (Z)
- `lohuwika run`: an output no longer replaces the measurement file of a `.stim` line or a profile of a part
  library; exit code 2, nothing is written
  ([docs/api/transient.md](docs/api/transient.md#files-that-are-never-replaced), LoHuWiKa#286). (Z)
- Library parts with `construction = "coupled"`, for example `generic_inductor_coupled`: `coupling` now has an effect in
  `lohuwika run` and `lohuwika library-test`; before, the second winding stayed at 0 V without a message. A part with
  `coupling` whose model has not exactly two `L` elements is refused with E1371. New in the crates: `Circuit::couple`,
  `PartDef::coupling` ([library/SPEC.md](library/SPEC.md#134-inductor-data-inductor), LoHuWiKa#287). (Z)
- `lohuwika run`: the bridge rectifier of LoHuWiKa#252 also runs with a series resistance in the diodes
  (`rs=10m`) and with `--fixed-step` (LoHuWiKa#281); before, `Newton iteration failed` or `source-ramp interpolation
  tolerance not reached`. Where the run stopped, it goes on with the voltages across the resistors as unknowns, which
  keep the leakage of the diodes. In a circuit with inductors, a fixed step that fails is redone
  with adaptive steps ([docs/api/transient.md](docs/api/transient.md#fixed-steps---fixed-step)). Runs that worked
  before keep their bits. (Z)
- `lohuwika run`: a net that only the leakage of blocked diodes holds has the right voltage behind a series resistance
  up to about 10 Ohm (LoHuWiKa#325). Before, two diodes in series with `rs=1m` gave -150.46 V instead of -162.58 V without
  a message, and `--fixed-step` stopped with `Newton iteration failed`. Rectifiers with an inductor and `rs` that stopped
  at the end of a pause run now ([docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)). (Z)
- Four more ways in which an output replaced a file of the user are a usage error (exit code 2): `run -o <dir>/` over an
  included file or a CSV of a part library, `--fft-out` with `.fft` lines in included files, a config with the old
  default name (`layout`, `mech`, `route`), and `report --pdf` over the waveforms or a netlist of a result
  ([docs/api/transient.md](docs/api/transient.md#files-that-are-never-replaced), LoHuWiKa#283). (Z)
- `lohuwika layout kelvin --dc`: a measuring part on the current nets that is turned by 180 degrees gives the same
  sense error as a straight one; before, -220.75 % instead of 20.75 %. `layout kelvin`: the tap and the length of the
  sense pair no longer depend on the pieces of a track that turns back on the shunt pad. `layout decoupling
  --save-config`: a call that fails, for example with E0704, no longer changes the config. New in the crate:
  `Graph::of_whole_tracks` ([docs/layout/kelvin.md](docs/layout/kelvin.md#limits-of-the-check), LoHuWiKa#284). (Z)
- `.dc`: a sweep that stops at a later point also tells which curves the points before used outside of their data
  (E1470), on standard error and in `--report`; before, only the error of the last point came
  ([docs/api/dc-sweep.md](docs/api/dc-sweep.md#output), LoHuWiKa#285). (Z)
- `lohuwika run --cosim`: a negative integer in a `float` field (`"volts": -1`) counts as in DRAFT section 4, in JSON
  and CBOR; before, it gave `P0004`. New conformance vectors
  ([negative-integers.jsonl](docs/protocol/conformance/README.md), LoHuWiKa#282). (Z)
- `lohuwika import asc`: nets like `vol_p` or `poly_in` in `E` and `G` lines are no keywords; before, the second
  net could change (`1p8` to `1.8p`) or the gain `4k7` stayed. A state machine with a variable `state` gives E0209 once
  ([docs/api/import-asc.md](docs/api/import-asc.md), LoHuWiKa#280). (Z)
- Power monitor with SPI: clocks and CS from `SIN` and B sources are read right whatever the largest step; before,
  pulses inside of one step were lost and the answer was wrong without a notice. New notice
  `SPI pulses can be missed` for sources that are too fast to follow
  ([docs/api/power-monitor.md](docs/api/power-monitor.md#pulses-inside-of-a-step), LoHuWiKa#279). (Z)
- `lohuwika import asc`: no default model `D`, `NPN`, ... when an included file defines it (the default won, wrong
  results without a warning), and a warning for an included file that cannot be read; names like `3p3` in `V(3p3)` stay;
  text after `;` is a comment; `4K7` also in `TEXT` elements, parameters of `X`, `.model` and `.subckt`
  ([docs/api/import-asc.md](docs/api/import-asc.md#included-files), LoHuWiKa#266). (Z)
- Expressions of part files: `asin(x)` and `acos(x)` have a finite derivative at 1 and -1; before, the run ended with
  `MNA has NaN or infinite coefficients`, also with the guard `asin(min(x, 1))`. An x above 1 counts as 1, below -1 as
  -1 ([library/SPEC.md](library/SPEC.md#153-functions), LoHuWiKa#275). (Z)
- `lohuwika run --steady-stop`: a measurement that needs times after the early end of the run is undefined and its
  `.check` fails; before, it used the last value and could pass. `.fft` gives E1030 then. The run no longer ends
  before the start time of `.tran`. `lohuwika-core`: `PatternSettings::stop_from`, `PatternReport::ended_at_s`;
  `lohuwika-spice`: `Stream::finish_run`, `Outcome::cut_off`
  ([docs/api/steady.md](docs/api/steady.md#measurements-after-an-early-end), LoHuWiKa#273). (Z)
- Limits of library parts: when a value leaves its range on both sides, the time (`.dc`: the point) in E1470 and in
  the reports is the first one on the side that the message names ([docs/api/ratings.md](docs/api/ratings.md),
  LoHuWiKa#277). (Z)
- `lohuwika layout loops` and `decoupling`: a loop that crosses itself in a corner or a pad no longer gets the area 0;
  its parts add up and the warning `crosses itself` comes. A piece that runs there and back across another one is no
  crossing any more ([docs/api/layout.md](docs/api/layout.md#tool-loops-current-loops-lohuwika033), LoHuWiKa#265). (Z)
- `lohuwika layout kelvin`: a load track that starts at the end of the sense track gives the same tap in one or several
  pieces, straight, bent or with branches; before, two pieces gave a false `kelvin_tap_position`
  ([docs/layout/kelvin.md](docs/layout/kelvin.md#limits-of-the-check), LoHuWiKa#269). (Z)
- `lohuwika run --format bin -o`: the file holds no folder of the netlist or of the part libraries, only file names;
  before, it held full paths, often with the user name. `--reuse` takes old and new files
  ([docs/api/cache.md](docs/api/cache.md#folders-in-the-files), LoHuWiKa#270). (Z)
- An output option that names the netlist, another input or another output of the same call is a usage error (exit
  code 2) before anything is written, for all commands; before, `lohuwika run x.cir -o x.cir` replaced the netlist
  ([docs/api/transient.md](docs/api/transient.md#files-that-are-never-replaced), LoHuWiKa#271). (Z)
- `lohuwika comm check --json` with an own limit from `[[comm_tolerance]]`: `source` names the project file and the
  reason, `verified` is `false`; before, both described the limit of the table
  ([docs/api/comm-tolerance.md](docs/api/comm-tolerance.md), LoHuWiKa#276). (Z)
- `lohuwika emi --period`: E1353 and the docs name 33.4 ns as the shortest period; before, they named 33.3 ns, which
  is refused, because 1 / 30 MHz is 33.33 ns ([docs/api/emi.md](docs/api/emi.md), LoHuWiKa#272). (Z)
- `lohuwika run --live`: when the first run cannot be built, it fails its checks, and `mc_stats` has the
  statistics and the yield of the other runs ([docs/api/live.md](docs/api/live.md), LoHuWiKa#268). (Z)
- Burst noise: mean rate and mean duration are as given also when the rise time is not much shorter than a burst or
  a gap. A longer rise time is refused with E0211, and the default is at most half of the mean gap. A
  series in which no time is shorter than the rise time stays the same
  ([docs/api/library.md](docs/api/library.md#noise-sources), LoHuWiKa#274). (Z)
- `lohuwika run --record on-fail` and `pre-post` keep `--max-ram`: the rows a run holds until its checks are known
  count, also when it passes. 51 steps with `--max-ram 8M --jobs 32` took about 100 MiB
  ([docs/api/step.md](docs/api/step.md#ram-budget), LoHuWiKa#267). (Z)
- `lohuwika layout kelvin`: the tap is the end of the sense track on the pad, also with corners, arcs or a track of
  the load there; tracks on the back of a shunt with plated holes give the same result as on the front; `--suggest`
  no longer proposes two net ties on the same pad ([docs/layout/kelvin.md](docs/layout/kelvin.md),
  LoHuWiKa#258). (Z)
- `--report html`: a message about a folder of the command line itself, for example `--library` without
  `library.toml`, no longer shows its whole path ([docs/api/report.md](docs/api/report.md), LoHuWiKa#259). (Z)
- Expressions of part files: nested `round`, `asin`, `acos` and `atan2` no longer take a time that doubles with
  each level; `round` nested 20 times took 18 s (LoHuWiKa#261). (Z)
- `.dc param`: the bounds of `.check` use the parameter value of the netlist, not the last one of the sweep;
  a source and a parameter with the same name can be swept together, column `param(<name>)`
  ([docs/api/dc-sweep.md](docs/api/dc-sweep.md), LoHuWiKa#262). (Z)
- Limits of library parts: a limit of 0 has a tolerance for the leakage of the solver; a curve with
  `extrapolation = "error"` in a branch of `c ? a : b` counts only while the branch is used; `.dc` reports a
  curve used outside of its data with E1470 ([docs/api/ratings.md](docs/api/ratings.md), LoHuWiKa#260). (Z)
- Currents of pins (`.probe i(x1.p)`) with many diodes behind the pin: 400 diodes with `cjo` take 1.3 s instead of
  4.2 s, same results (LoHuWiKa#263). (Z)
- Co-simulation: an endpoint with `checkpoint` that answers a late UART byte keeps the right byte, and a
  short answer time no longer gives thousands of windows. Without `checkpoint` the notice
  `UART byte sent before an output event changed its frame` also comes when the frame is bad or gone at
  the end. A late byte with `checkpoint` now arrives one window later (LoHuWiKa#156). (Z)
- `lohuwika run` with `--jobs` and `--max-ram`: the memory of a written result is free before the next run
  starts; before, the program could take one result more than the budget (LoHuWiKa#255). (Z)
- `lohuwika run` with a stored result (`--cache`, `--reuse`) and `--save`: ratings and the curves of the HTML
  report used the wrong columns, a violated rating could be reported as "no violations" (LoHuWiKa#256). (Z)
- Result cache: the size limit and `lohuwika cache clear` delete only files the cache made; before, they
  deleted every `*.bin` and `*.tmp` in a folder set with `cache_dir`. A cache folder inside of a library
  folder works, `cache: stored` only when the entry is still there, no panic on a damaged time in a
  `--reuse` file (LoHuWiKa#257). (Z)
- `lohuwika run`: a hit of `--cache` or `--reuse` with `--save` unpacks only the saved columns,
  and blocks are checked and unpacked on several threads: about 10 times as fast for one of 100
  signals, before slower than a new run. New in the crate: `Packer::unpack_columns`,
  `Table::keep_columns`, `Table::push_kept` (LoHuWiKa#226). (Z)
- The page of `lohuwika run --report html` showed the whole folder of included files and library
  files in its messages, for example the home folder with the user name (LoHuWiKa#251). (Z)
- Trace log: the home path before a full stop (`cannot open /home/al.`) is shortened to `~` too
  (LoHuWiKa#249). (Z)
- Trace log of the CLI: `detail` is the last `--detail`, a refused `--version x` is recorded as
  `usage`, `result_bytes` counts the bytes written also with `store_results` (LoHuWiKa#088). (Z)
- Trace log: texts starting with `Authorization` are redacted (before: never); the home path is
  no longer cut out of a longer path (`/tmp/home/al/x`), and is shortened before a line
  break too (LoHuWiKa#087). (Z)
- `lohuwika layout --compare`: an unchanged board gives trend `same` and `delta` 0 for every
  value; the numbers of `hotspots` in `field` are compared too, by position; pads with the
  same number pair in their order. `--detail summary` cuts lists at any depth
  (LoHuWiKa#089). (Z)
- CI action: report name of a netlist without extension in a folder with a dot (`tests/a.b/net`
  gives `net.*`, before: `a.*` or a wrong "two netlists named" error) (LoHuWiKa#093). (Z)
- `lohuwika run`: PWM into an LED strip on an inductive line runs (LoHuWiKa#160). At steps below
  1 % of the maximum step, nodes that only inductors join to ground do not limit the step; the
  voltages of the capacitances and the currents of the inductors do. `--fixed-step`: a step in
  which a diode turns on is redone with finer steps if the current of a capacitance would ring.
  (Z)
- `lohuwika run`: a bridge rectifier with an inductor on the mains side and diodes without
  capacitance runs (LoHuWiKa#252); before, `Newton iteration failed` when the diodes stop the
  current. Where the run stopped, the step gets one more try with backward Euler from the last
  point. Runs that worked before keep their bits. (Z)
- `lohuwika run`: a current sink with opamp on 2.5 uH and 50 nF runs with `abstol=1e-12`
  (LoHuWiKa#224). The step control follows node voltages only down to 2e-11 V, below that is
  rounding. The rounding estimate of the last Newton attempt uses 16 sign patterns, not 4. (Z)
- `lohuwika run`: a power stage with large capacitors, small series resistances and wiring
  inductances runs (LoHuWiKa#223); before, `Newton iteration failed` or `maximum step count`
  at the start. Steps below 1e-5 of the maximum step are judged by the voltages across the
  capacitances, not by node voltages. (Z)
- `lohuwika run`: a hard short on an inductive line runs (LoHuWiKa#170). The last attempt at the
  smallest step accepts an update that is only rounding, e.g. the current of a voltage source
  next to a large diffusion capacitance. Runs that worked before keep their bits. (Z)
- `lohuwika run` no longer stops with `Newton iteration failed` where only more iterations are
  missing (LoHuWiKa#169), e.g. a leakage current through a blocked LED string: before the
  adaptive run gives up at the smallest step, that step gets one attempt with 200 Newton
  iterations instead of 10. Runs that worked before keep their bits. (Z)
- `lohuwika layout dc` and `field`: a via inside a pad (via in pad, thermal vias) joins its
  layers; before, E0900 `no path from source`. The warning `cells have copper of two nets`
  counts each cell once. New in the crate: `dc::Solution::via_current` (LoHuWiKa#090). (Z)
- `--cache`: the time compared with `cache_min_seconds` is the simulation alone. Before, a slow
  lookup counted too and a short run was stored (LoHuWiKa#228). (Z)
- `lohuwika run --cosim`: system texts in the errors E1020 and E1028 are one line; German
  Windows breaks the text of a lost connection into two (LoHuWiKa#244). (Z)
- `.options method=gear` with step control: the step grows again after a corner of a source;
  before, a `pulse` source on a plain RC ended with `maximum step count 3000000 exceeded`
  (LoHuWiKa#225). Rows of runs with `method=gear` change. (Z)
- `run --cache` with `--library`: part files, manifests and data files of a library
  dependency outside the `--library` folder are in the cache key; before, a changed part
  there gave a hit with the old result. Directory links in a library folder are no longer
  followed for the key: two links to a parent folder hung the run. Affected old entries are
  misses once (LoHuWiKa#188, docs/api/cache.md). (Z)
- `lohuwika run --reuse`: a `--format bin` file of a run with a `.tran` start above 0 has no
  key and ends with E1461; before, `.meas` values differed from a new run with exit 0. The
  file lacks the rows before the start (LoHuWiKa#187). (Z)
- `run --cache`: new cache entries are readable by the user only (mode 600 on Linux and
  macOS, whatever the umask); an existing folder keeps its rights. Windows: entries inherit
  the folder ACL, documented in docs/api/cache.md (LoHuWiKa#189). (Z)
- `lohuwika run --thin <e>`: tolerance is `e` x largest magnitude of the column + 1e-6, as
  documented; before, the 1e-6 was missing and a 1e-10 ripple on a 1 nA peak kept every row
  (LoHuWiKa#185). Runs without `--thin` unchanged. (Z)
- Results moved to the temporary file: a block that cannot be read back gives `NaN` rows
  instead of zeros or other numbers; a packed block whose bytes are not all used counts as
  damaged (LoHuWiKa#186). (Z)
- `.step` in an include file next to one in the netlist file: one E1053 error before any
  run instead of every step failing; a run whose rows cannot be written says so
  (LoHuWiKa#207). (Z)
- `.step`: a very large number of runs no longer wraps to 0 (exit 0 without a run); it is
  E1050, also for a single line with 10^30 values or more, and `dec`/`oct` name their real
  number of runs (LoHuWiKa#206). (Z)
- Compiled solver: the operating point tries a shorter step only after a Newton failure, as
  the general solver; a singular step or a failed source check ends the search there
  (LoHuWiKa#205). (Z)
- Several solver cores (`--threads`): when one core failed while another still worked, the
  run could free memory that core still used; the error now names the failure:
  `a core of the solver failed: <text>` (LoHuWiKa#204). (Z)
- The check of LoHuWiKa#179 (current into a node without a DC path) also finds voltages below
  1 kV: 0.5 nA into a capacitor started at 500 V, now at 0 V with the known warning. Nodes
  that only see leakage of blocking parts unchanged (LoHuWiKa#181). (Z)
- A DC voltage across an inductor without resistance no longer starts the transient from a
  meaningless current (1 V across 1 mH: 1.46e9 A). The run starts from 0 V and 0 A with the
  known warning; `.op` fails with `operating point: a DC voltage across an inductor without
  resistance`. Other results byte-identical (LoHuWiKa#180). (Z)
- `.ic v(<net>)=<value>` without `uic` holds the net while the operating point of `.tran` is
  computed. Before, it had no effect and gave no message: an RC charged to 5 V started at
  0 V. Results of such netlists change; with `uic` and without `.ic` byte-identical. `.ic`
  at a net fixed by a voltage source gives a notice (LoHuWiKa#182). (Z)
- A current into a node without a DC path (integrator of a regulator model) no longer
  starts the transient from a voltage that only the helper conductance of 1e-12 S holds
  (1 uA: 1e6 V). The run starts from 0 V with the known warning; `.op` fails with
  `operating point: a current flows into a node without a DC path`. Other results
  byte-identical (LoHuWiKa#179). (Z)
- `lohuwika run --cosim`: a new `pwm` with `pin` and `pin_n` exchanged keeps the dead time; a
  new `pwm` with the other polarity and the same levels gives no pulse (LoHuWiKa#158). (Z)
- `lohuwika run --cosim`, endpoints without `checkpoint`: an output event in the last ps
  before the stop time no longer ends the run with E0350. An input that comes when the
  endpoint is at the stop time gives the notice `input at <t> s lost` (LoHuWiKa#157). (Z)
- `lohuwika run --cosim`: a running `pwm` with `pin_n` that changes to 0 % or 100 %
  keeps the dead time. Before, one pin turned off and the other on at the same
  time (LoHuWiKa#149). (Z)
- `lohuwika layout field --view`: a zone on `F&B.Cu` or `*.Cu` has its outline on
  every one of its layers; before it had none (LoHuWiKa#091). (Z)
- `lohuwika run --cosim`: a pin with `uart_baud` gives one byte per frame, with the
  value of the final engine run, also when an output event comes inside the
  frame (example: byte sent bit by bit with `edge`). Before, an endpoint without
  `checkpoint` also got wrong bytes. No `UART frame ... dropped` notice from a
  discarded run, and the notice of a late byte names its reason
  (LoHuWiKa#154). (Z)
- `lohuwika run --cosim`: `checkpoint` per endpoint, also with `adc` pins and
  with several endpoints. An endpoint that ran past the output event of another
  one goes back, so its `sample` answers and inputs come from the final engine
  run, and the order in the file does not change them. Before, `sample` could
  give the voltage of a discarded run without a notice. Endpoint without
  `checkpoint`: new notice `cosim: <endpoint>.<pin>: sample answered before an
  output event at <t> s (no checkpoint)` (LoHuWiKa#148). (Z)
- `lohuwika run --cosim --events`: a failed write or flush of the events file is
  E1027 `cannot write events file <file>: <reason>`, exit 1, no CSV. Before,
  the events were lost with exit 0. `dead_ps` of a `pwm` event is in the file
  exactly when it is not 0, as documented; before, it depended on `pin_n`.
  Everything else byte-identical (LoHuWiKa#146). (Z)
- `lohuwika run --cosim`: `pwm` with `dead_ps` > 0 at `high_ps` = `period_ps`
  or 0 gives constant levels on `pin` and `pin_n` (protocol draft 9.6).
  Before, the active pin switched off for the dead time in every period.
  Other duty values unchanged (LoHuWiKa#145). (Z)
- `lohuwika run --cosim` ends at the stop time for every `.tran`. Before, it
  hung for some values (`.tran 1u 200u`, `10n 3u`, `10u 10m`), for steps of
  10 fs or less, and when a UART frame on an input pin was open at the stop
  time or ended within 1e-14 s of an engine step. An output event at the last
  ps of a stop time between two ps no longer fails with E0354. Runs that ended
  before are byte-identical (LoHuWiKa#144). (Z)
- `lohuwika run --cosim`: an endpoint that sends `bye` and closes is reported as
  E1023 `endpoint <name> stopped: <code> <text>` also when the next message of
  the engine can no longer be sent. Before: E1028 `connection lost: Broken
  pipe`. Without `bye` still E1028, same text (LoHuWiKa#147). (Z)
- `lohuwika route` and `check_board`: a board with more than 63 copper layers
  is E1360 `<n> copper layers; at most 63 are supported`, exit 1, nothing
  written. Before, 65 layers ended with exit 3 and unrouted nets (layer 64
  wrapped onto layer 0), 64 layers gave through vias no layer, and a debug
  build panicked. Boards up to 63 layers unchanged (LoHuWiKa#139). (Z)
- `lohuwika route`: the grid margin covers the middle of a diagonal step also
  for required distances below 0.875 grid (for example a 0.15 mm track at a
  keepout on grid 0.1 mm). Before, such a step could come about 1 um too close
  and the net was dropped with `clearance check failed`. Routes with larger
  distances unchanged (LoHuWiKa#125). (Z)
- `--fixed-step`: after a switch event (`S` element, gate driver) the run
  settles with adaptive steps as after a B-source jump. A half bridge of two
  switches into an unresolved LC gave 7.31 mA instead of 4.92 mA (analytic
  4.922 mA). 4 golden fixed-step switch cases get new sample counts, other
  cases unchanged (LoHuWiKa#137, TC-137-1). (Z)
- `--fixed-step`: after a jump of a B source (comparison, step in `time`) the
  run takes adaptive steps until the ringing has died out, then fixed steps
  again. Small currents next to fast switching (unresolved LC ringing
  rectified by a current sense) were up to 16 times too large; now within
  0.1 % of the analytic value (LoHuWiKa#119). (Z)
- `--fixed-step`: a PULSE/PWL ramp into a B source with a threshold no longer
  stops with `source-ramp interpolation tolerance not reached`; the jump is
  placed to `1e-9` of the maximum step. Runs that worked before are
  bit-identical (LoHuWiKa#117). (Z)
- `lohuwika route`: `--grid 1e-300` (and every grid with too many cells) is
  E1369 at once instead of hanging; above 2^128 cells the text says
  `grid has more than 340282366920938463463374607431768211455 cells`. A blind
  or buried via on no copper layer is E1360 `via at (<x>, <y>): layers ...
  are not copper layers` instead of a panic. A panic in a routing worker
  reaches the caller instead of counting its nets as routed (LoHuWiKa#126). (Z)
- `telegraph(...)` sources are limited to 1000000 toggles up to the `.tran`
  stop time (E1341), checked before the trace is built; was an unlimited
  allocation (LoHuWiKa#129). (Z)
- `lohuwika route` and `lohuwika report --watch` share one Ctrl+C handler; each
  command resets the stop flag at its start. In one process (callers of
  `lohuwika_cli::run`) Ctrl+C now stops the running command, and a `route`
  after an interrupted one routes normally. New `lohuwika_cli::request_stop`;
  `lohuwika_route::STOP` removed (LoHuWiKa#124). (Z)
- Tests: read-only folder tests no longer fail as root (Docker, CI); they
  probe first and print `skipped: folder writable (root?)` (LoHuWiKa#121). (Z)
- Version tests compare with the Cargo version instead of `0.1.0-dev`, so a
  release passes them (LoHuWiKa#132, TC-132-1). (none)
- Version tests: CLI and core form checks use one SemVer pre-release rule
  (dot-separated non-empty identifiers of letters, digits, `-`): `1.0.0-rc-1`
  passes, `0.1.0-a..b` and `0.1.0-dev.` fail in both (LoHuWiKa#138, TC-138-1).
  (none)
- `lohuwika report --checks ""` (or `","`) is a usage error (exit 2) instead of
  E1306 `all excluded`; `[report] checks = []` gives E1306
  `(empty check list)` (LoHuWiKa#130). (Z)
- libcheck rejects a frequency `<= 0` in a ferrite bead `z_vs_frequency`
  (E0033); every bead that passes builds in the engine (LoHuWiKa#131). (Z)
- `lohuwika robust`: the drift label shows the percentage as given (`+7%`, not
  `+7.000000000000001%`); drift of an interference source scales only its
  level (`rms`, `level`, `amp`, telegraph `low`/`high`), no longer harmonic
  orders or times (was E1341) (LoHuWiKa#127). (Z)
- EFT sources: a time step that lands on a pulse start now belongs to that
  pulse, so its 5 ns front gets the fine step limit; before, about 1 in 10
  pulses of a burst peaked low (389 V instead of 500 V into 50 Ohm)
  (LoHuWiKa#128). (Z)
- `Circuit::nmos`, `Circuit::diode` and LED strands reject NaN and infinite
  parameters (`invalid NMOS parameters`, `invalid diode parameters`,
  `invalid LED curve parameters`) like `pmos` (LoHuWiKa#050). (Z)
- A probed behavioural current source without function reports 0 A, so the
  current columns of a transient result stay aligned (LoHuWiKa#051). (Z)
- Sparse LU refactor treats a NaN below the pivot (from `inf - inf` in the
  update) as a bad pivot, so the solver re-analyses and falls back to dense
  LU instead of failing with `non-finite MNA result` (LoHuWiKa#052). (Z)
- Golden test on Linux: strict list of the 4 known deviations with ceilings
  instead of a red CI job (TC-044-1, until LoHuWiKa#009). (Z)
- CLI golden test expects the platform path separator (TC-001-1). (Z)
- `DoubleDouble::pow` of a negative base with an integer exponent gives the
  signed power like `f64::powf`, not NaN. (Z)
- LTE statistics output in English: `LTE-limit`. (Z)
- CI builds clippy, tests and the library check with `--locked`. (Z)
- `serde`, `serde_core`, `serde_derive` 1.0.229 -> 1.0.230: 1.0.229 was
  yanked (`cargo deny` was red). (Z)
- `serde_json` 1.0.154 -> 1.0.157: fixes RUSTSEC-2026-0649, -0650, -0659
  (`cargo deny` was red). (Z)
- CI: Rust 1.100.0 and cargo-deny 0.22.2 pinned, timeouts, weekly run for new
  advisories, older runs of the same branch cancelled. (Z)

### Added

- `lohuwika run --cache`, `--no-cache`, `--reuse <file.bin>`, `lohuwika cache info|clear`:
  a repeated run takes the stored result if nothing that decides the values changed (key:
  netlist lines without comments and output-only directives, library files, all settings,
  engine build; compared completely). Same output as a new run. Project file
  `[simulation] cache`, `cache_min_seconds`, `cache_max_megabytes`, `cache_dir`. Limit 2 GB or
  10 % of the free disk. `run --format bin` stores key and counters (offset 20 of
  `LHWKTAB2`). Codes E1460, E1461, W1460, W1461. docs/api/cache.md. Rust API:
  `Settings::key_text`, `Table::push_row`, `Table::room` (LoHuWiKa#166). (Y)
- Long runs no longer die when the RAM is full: result blocks that leave the RAM are
  packed without loss into an unnamed temporary file (`TMPDIR`; Linux `/var/tmp`),
  disk full: packed in RAM; no room at all: exit 1 `out of memory for results at t =
  <t> s; use --save, --digits or --thin`. The free RAM comes from the own cgroup and its
  parents. `run --format bin` writes the packed format `LHWKTAB2` (43 % of 8 bytes per
  value, long class of suite50); `convert` reads versions 1 and 2. New `--digits 6..17`
  (bin), `--save v(a),i(l1)` and `.save`, `--thin <e>` (CSV and bin).
  docs/api/table-file.md with a Python reader. Rust API: `Table::kept`,
  `Circuit::run_table_keeping`, `Simulation::save`, module `pack` (LoHuWiKa#165). (Y)
- `lohuwika run --fast[=1|2|3]` and `.options fast=1|2|3`: fast mode with looser
  tolerances, about 2 to 3 times faster on long runs, larger errors. Never on by
  itself; every fast run prints a notice, the run report names mode and level (report
  1.3). A guard keeps lasting oscillations at 200, 100 or 50 points per period. After
  a Newton failure the run repeats at the next finer level. New option `--max-step
  <seconds>` in both modes, wins over the `.tran` tmax. docs/api/fast-mode.md.
  Rust API: `Settings::fast`, `ImportOptions` fields `fast` and `max_step` (struct
  literals need `..ImportOptions::default()`) (LoHuWiKa#164). (Y)
- Transient runs of the CLI compile the circuit to machine code (x86-64; other
  systems use the same plan as a table). No compiler needed. Circuits with
  parts outside the fast path run on the general solver; `--timing` names the
  reason (LoHuWiKa#162). (Y)
- `lohuwika run --format bin` and `lohuwika convert`: binary result file, see
  [docs/api/table-file.md](docs/api/table-file.md). `--threads` limits the
  cores. The output file is written after the run (LoHuWiKa#162). (Y)
- `lohuwika robust` prints the warnings of the engine per run on standard error, for example
  `R1 open: warning: ...`; table, report and exit code unchanged (LoHuWiKa#159). (Y)
- Supply current per power state: library parts with `[power]`, `[[power_states]]` and
  `[[peaks]]`; states from `lohuwika run --power <file.csv>` or from the `power` messages of a
  co-simulation endpoint (key `part`). New `.meas tran` functions `i_step` and `i_peak`; run
  report 1.2 with time and energy per state. Microcontroller parts
  `generic_mcu_dual_core_wifi_ble` (ESP32-S3), `generic_mcu_cortex_m4_168mhz` (STM32F4),
  `generic_mcu_cortex_m0plus_64mhz` (STM32G0), `generic_mcu_avr8_20mhz` (ATmega328P) with
  datasheet values; example `examples/esp32s3-power`; `lohuwika report --library <dir>` for
  netlists with library parts (LoHuWiKa#106). (Y)
- `lohuwika run` (also with `--cosim`) and `lohuwika test` print the warnings of the
  engine on standard error as `warning: <text>`: coarse fixed step, transient
  started from 0 V without an operating point. Exit code and CSV unchanged.
  Library: `Circuit::run_with_warning`; `SimResult::warning` holds all
  warnings, one per line (LoHuWiKa#151). (Y)
- Library parts in netlists: `lohuwika run --library <dir>` with cards
  `X1 out 0 generic_capacitor capacitance=10u +esr`; parts of kind `primitive`,
  `subcircuit` and `behavioral`, parts in parts, features, signals as columns
  `s(x1.<signal>)`. `lohuwika library-test <dir> [--part <id>]` runs the reference
  tests of a library. Loads and noise sources follow with LoHuWiKa#011. Codes
  E0200 to E0211, `docs/api/library.md`. Netlists without library parts:
  output byte-identical (LoHuWiKa#010). (Y)
- Example `examples/esp32-demo`: ESP32-S3 with LED, UART and button line runs
  its real firmware in lohuwika-emu (`lohuwika run --cosim`); pin map,
  measurements with limits, reference report `expected.json` (LoHuWiKa#058). (Y)
- Run report 1.1 (`lohuwika run --report json`): every measurement has `time`,
  the time its value belongs to (`find` its `at`, `max`/`min` first point with
  the value, `trig/targ` the targ crossing, else `null`). All 1.0 fields,
  values, table and JUnit unchanged (LoHuWiKa#142). (Y)
- `lohuwika test <project> [--test <name>]... [--json] [-o <csv>]`: runs the
  `[[tests]]` of the project file (`run = { analysis = "tran", stop }`,
  `expect` with `probe` `v()`/`i()`, `at` or `over`, `min`/`max` with units),
  all tests in one call or chosen ones; text lines or JSON test report 1.0
  (`failure.check`, `value`, `unit`, `time`); exit codes as `lohuwika run`;
  codes E1440 to E1443. The `[[tests]]` keys are a fixed part of the INT-09
  sidecar format. Spec: `docs/api/test.md` (LoHuWiKa#141). (Y)
- `lohuwika run --cosim <file.toml> [--events <file>]`: co-simulation with
  firmware endpoints (lohuwika-emu) over the protocol draft, LoHuWiKa is time
  master. Output pins as sources with `r_out` (`edge`, `pwm`, `pulses`,
  `uart`), input pins with hysteresis threshold detection and optional UART
  decoding, `adc` pins answer `sample`; early stop, rollback through
  snapshots, endpoint `checkpoint`/`restore`; CBOR and JSON lines; errors
  E1020 to E1029. New crate `lohuwika-cosim` (own CBOR codec, no new
  dependency); engine: `Circuit::pin_driver`, `Transient::drive`,
  `Transient::advance_past` (E0355 to E0357). Results without `--cosim`
  unchanged. Docs: `docs/api/cosim.md` (LoHuWiKa#057). (Y)

- Engine: stepwise transient `Transient` (`start`, `advance_to`, `snapshot`,
  `restore`, `result`) and `Snapshot` (cloneable, `size_bytes`) in
  `lohuwika-core`; `Circuit::run` is one piece of it, results bit-identical.
  Piece ends are breakpoints. Errors E0350 to E0354 (LoHuWiKa#029). (Y)
- Tests: ESP32 / ESP32-S3 power-on and fault scenarios (LoHuWiKa#135): hot
  plug with only ceramic capacitors, UART before power, 5 V on an ADC pin,
  VDD ramp against the EN RC, Wi-Fi TX peak on a weak supply; safe and bad
  variant each, limits as `.check`; `docs/esp32-power-faults.md`. (Z)
- SPICE import: diode `rs` and BJT `rb`, `re`, `rc` (ohm, default 0). A value
  above 0 adds a series resistor and an internal node with the ngspice name
  (`d1#internal`, `q1#base` ...), also a CSV column; negative values are an
  import error. Matches ngspice within 0.5 % (LoHuWiKa#120, TC-120-1). (Y)
- `lohuwika run --max-steps <n>` (LoHuWiKa#118): step limit of a transient run.
  Default: the larger of 3 000 000 and `100 * tstop / maximum step` instead
  of a fixed 3 000 000; long switching runs finish. Error text names the
  limit, the time reached and the option. `Settings::max_steps`,
  `Settings::step_limit` (docs/api/transient.md). (Y)
- Interference sources (LoHuWiKa#104): source functions `mains` (harmonics,
  dips), `eft`, `surge`, `esd`, `rfam`, `wifi`, `telegraph` for V and I
  elements; subcircuit library `library/spice/interference.lib` with mains
  source, dimmer, switch-mode supply, motor inrush, compressor, random load,
  EFT, surge (combination wave generator, 2 Ohm and 12 Ohm coupling), ESD,
  conducted RF and Wi-Fi coupling; errors E1340, E1341; notices for levels
  outside the standard and for a too large `.tran` maximum step, which the
  engine then reduces near the pulses; example `examples/emc-immunity`; docs
  `docs/parts/interference.md`. (Y)
- `lohuwika report <project|netlist|folder> --pdf <file>`: PDF report (A4, PDF
  1.7, own embedded font) of the check results of runs (`--report json`) and
  layout results (`--json`): title page with version, date, Git commit and
  sources; summary table; one page per check with plot and netlist lines.
  Check selection by `[report] checks`/`exclude` in `<name>.lohuwika.toml` or
  `--checks`/`--exclude`; `--list-checks`; `--watch` writes it again within
  2 s after a change; `--date` for byte-identical output. Codes E1300 to
  E1307 (LoHuWiKa#096). (Y)
- Protocol draft: capability and message `power` (DRAFT 9.14): the endpoint
  reports power state changes per domain (`domain`, `state`, optional
  `clock_hz`, `detail`); additive, draft version stays `0`. Conformance
  vectors `docs/protocol/conformance/power.jsonl`, checked by test
  `protocol_draft` (LoHuWiKa#097). (Y)
- `lohuwika robust <netlist>`: robustness test. Opens, shorts and drifts one
  part at a time (1 TΩ open, 1 mΩ short, value ± `--drift` %), runs the
  `.check` lines per variant and reports which fault breaks which check,
  criticality per part and `--json` (`docs/api/robust.md`). Variants run in
  parallel (`--threads`), order fixed. Errors E1310 to E1315 (LoHuWiKa#100). (Y)
- `lohuwika mech modal <board>`: eigenfrequencies of a board (Mindlin plate,
  MITC4, membrane part) with mounting holes (`fixed`, `pinned`, `free`), edge
  clamps and part masses (`[[mass]]` or footprint property `mass_g`); text,
  `--json` (`docs/api/mech.md`, `mech.schema.json`), one PNG per mode;
  errors E1330 to E1336. Validated against Navier (within 2 %) and free-free
  rigid modes (LoHuWiKa#103). (Y)
- `lohuwika route <board.kicad_pcb>`: multicore PathFinder autorouter for KiCad 10
  boards, new crate `lohuwika-route`. Net classes and custom rules, keepouts,
  plane layers (`[route.layers]`), 45° smoothing, new board file
  `<board>-routed.kicad_pcb`, progress per pass, `--resume` and Ctrl+C,
  result independent of `--threads`. Codes E1360 to E1369. Based on Henry's
  prototype (LoHuWiKa#107). (Y)
- `lohuwika layout` skips the `[route]` section of `lohuwika-layout.toml`
  (LoHuWiKa#107). (Z)
- Inductor types (LoHuWiKa#109): library table `[inductor]` (SPEC 13.4) with
  `construction` (10 types), `l_vs_current`, `coupling`, bead
  `z_vs_frequency`/`z_vs_current`, PCB spiral geometry (modified Wheeler),
  stray-field keys for LoHuWiKa#110; unit `m^2`; codes E1370 to E1372. Engine:
  `Circuit::saturable_inductor` (L(I) in transient, notice above the table,
  `SimResult::notices`), `Circuit::coupled_inductors` (mutual inductance),
  `magnetics::FerriteBead` (DC-bias derated impedance). 10 generic parts,
  `docs/parts/inductors.md`. Library parts get the engine data with
  LoHuWiKa#010. (Y)

- Website in `site/` (Home, Features, Download, Docs, Licence; plain HTML
  and CSS, no JavaScript) for GitHub Pages, deployed from `main` by
  `.github/workflows/pages.yml`; download table from `site/releases.json`;
  social preview images; test `site` checks links, images and the table
  (LoHuWiKa#073). (Z)
- Getting started guide `docs/GETTING_STARTED.md` (install, first run, CSV,
  own `.meas`/`.check`, `.op`, CI) for Linux and Windows; a test runs all its
  commands; README links it at the top (LoHuWiKa#076). (Z)
- DC operating point: `.op` without `.tran` prints `name,value,unit` (node
  voltages, voltage source currents); with `.tran`, `--op-out <file>` writes
  it. Same values as the transient start (pseudo-transient continuation);
  `notice: op converged with pseudo-transient continuation` when a direct
  Newton solve fails; E1040 when it does not converge. Rust:
  `Circuit::operating_point`. Doc `docs/api/operating-point.md` (LoHuWiKa#061). (Y)
- Examples `examples/rc-lowpass`, `buck-12v-to-5v`, `led-pwm`,
  `opamp-inverting`: netlist with `.meas`/`.check` and README with expected
  values; test `examples_run` runs all of them (LoHuWiKa#059). (Z)
- `lohuwika --version --json`: version, API version (`0.1`), co-simulation
  protocol (`0`) and library format (`0.1`) as one JSON line. Rust:
  `lohuwika_core::version::VersionInfo`, `check_compat`, `API_VERSION`,
  `RPC_INCOMPATIBLE` (`-32010`). Spec of the JSON-RPC version fields in
  `docs/api/VERSION.md`; compatibility table in the README (LoHuWiKa#020). (Y)
- Release archives: `scripts/package.sh` (Linux `.tar.gz`) and
  `scripts/package.ps1` (Windows `.zip`) with `dist/SHA256SUMS`,
  byte-identical for the same commit; guide `docs/RELEASING.md`
  (LoHuWiKa#077). (Z)
- GitHub Action (`action.yml`, downloads the release archive and checks its
  SHA-256, runs every netlist of a glob with JUnit and JSON reports, output
  `failed`) and `Dockerfile` (Rust 1.100.0, `--locked`, Debian slim with only
  `lohuwika`) for circuit tests in CI; examples in `examples/ci/`, guide
  `docs/ci.md` (LoHuWiKa#056). (Y)
- Run report files: `lohuwika run --report json <file>` (schema
  `docs/api/report.schema.json`) and `--report junit <file>` (one testcase per
  `.check`), also on failed checks and errors; codes E1010 to E1014,
  `docs/api/report.md` (LoHuWiKa#055). (Y)
- Measurements and checks for CI: `.meas tran` (`max`, `min`, `avg`, `rms`,
  `pp`, `integ`, `find`, `trig`/`targ`, `duty`) and `.check <name> min= max=`
  in the netlist; table on standard error, exit code 3 and
  `error E1001` when a check fails; CSV unchanged. Codes E1000 to E1004,
  `docs/api/measurements.md` (LoHuWiKa#054). (Y)
- Layout tool `field`: current flow on the board (`lohuwika layout field
  <board> --view <file>`): self-contained HTML viewer without network
  (potential as colour, current density arrows, click for V, |J|,
  direction and track width, streamlines from pads and vias across layers),
  hotspots in the JSON (largest |J|, overloaded vias, necks), `--png-dir <dir>`
  per layer, `--ref-net`. Codes E0940 to E0942 (LoHuWiKa#046). (Y)
- Layout tool `dc`: DC current distribution and voltage drop in the copper
  of the saved board (`lohuwika layout dc <board>`): grid per copper layer,
  pads as ideal conductors, via barrels, parts between pads, sources and
  sinks by pad or area (`[[dc_source]]`, `[[dc_sink]]`, `[[dc_element]]`),
  currents, pad voltages, largest current density, copper loss,
  `--loss-out` (loss per cell) and `--png`; temperature per cell through the
  API. Codes E0900 to E0904 (LoHuWiKa#036). (Y)
- Layout analysis on the saved KiCad 10 board, new crate `lohuwika-layout`:
  `lohuwika layout info <board.kicad_pcb>` (counts, board size, layers, nets,
  footprints, zones), config `lohuwika-layout.toml` with entries and groups,
  `--json` with byte-identical output, `--detail summary|full`,
  `--save-baseline` and `--compare` with trend per value. Codes E0700 to
  E0708 (LoHuWiKa#032). (Y)
- Trace log of tool calls, new crate `lohuwika-trace`: `lohuwika --trace <dir>`
  or env `LOHUWIKA_TRACE` writes one JSON line per call (arguments redacted,
  answer size, estimated tokens, time, error); `lohuwika trace stats` and
  `lohuwika trace compare [--fail-above <percent>]`. Rule for `detail`, paging
  and `truncated` in `docs/api/trace.md` (LoHuWiKa#045). (Y)
- New crate `lohuwika-math`: `exp`, `ln`, `ln_1p`, `powf`, `sin`, `cos`,
  `atan`, `tanh`, `sinh`, `cosh`, `cbrt` with the same result bits on every
  system and CPU (no FMA, no runtime path). Used by the engine since
  LoHuWiKa#009. (Y)
- Co-simulation protocol draft (version 0) in `docs/protocol/DRAFT.md`:
  transport, framing, handshake, time model, 13 messages, error codes. Draft
  only, may still change. (Z)
- Shared agent workflow, product plan, ticket and decision system. (Z)
