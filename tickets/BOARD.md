# Ticket board

Last updated: 2026-12-30. Rules: [README.md](README.md). Only the state on `dev`
counts.

| # | Title | Status | Difficulty | Locked by | Target | Needs |
|---|---|---|---|---|---|---|
| 027 | [AI step log with trace, undo and removal of single steps](027-step-log-undo/rd.md) | blocked | expert | - | dev | 022 (done), 026 (done), 241 |
| 028 | [MCP tools: edit the schematic](028-mcp-sch-edit/rd.md) | blocked | hard | - | dev | 021 (done), eda#002 |
| 040 | [PCB bending from screws and connector force (late, draft)](040-pcb-bending/rd.md) | draft | expert | - | dev | 032 |
| 047 | [EMC: high-frequency return current paths and near field in the viewer](047-hf-return-current-emc/rd.md) | in-progress | hard | dennisclaude1 | dev | 046 (done), 049 (done) |
| 053 | [Main installer: LoHuWiKa and Studio, emu and eda optional](053-main-installer/rd.md) | blocked | hard | - | dev | emu#018, eda#006, 020 (done), legal question "Joint installer" |
| 080 | [Model order reduction (PRIMA) for PEEC board networks](080-prima-reduction/rd.md) | in-progress | expert | dennisclaude1 | dev | 049 (done; R and partial L, no C) |
| 172 | [ESP32-S3 power example: light sleep and radio from real firmware](172-esp32s3-power-example-real-firmware/rd.md) | blocked | medium | - | dev | 106 (done), emu#063, emu#064 |
| 200 | [Shooting: perturbed periods in parallel](200-shooting-parallel-periods/rd.md) | blocked | hard | dennisclaude1 | dev | 030, [decision](../decisions/open/2026-12-23-200-speed-up-8-cores.md) |
| 201 | [GPU: many runs of one small circuit at once](201-gpu-batch-runs/rd.md) | paused | expert | - | dev | none |
| 210 | [Mutation test baseline (cargo-mutants)](210-mutation-baseline/rd.md) | in-progress | medium | dennisclaude1 | dev | none 
| 241 | [Event stream: source is the event channel of the KiCad fork](241-fork-event-source/rd.md) | blocked | medium | - | dev | 026 (done), eda#004 (event channel in the fork merged) |
| 334 | [lohuwika-mcp against a real KiCad 10.0.8, on Linux and Windows](334-mcp-real-kicad/rd.md) | ready | easy | - | dev | - (needs a machine with KiCad 10.0.8) |
| 361 | [Capacitance of copper in the simulation](361-board-parasitic-capacitance/rd.md) | ready | expert | - | dev | none (360 done) |
| 363 | [Wave propagation: 3D full-wave field solver (FDTD)](363-full-wave-fdtd/rd.md) | draft | expert | - | dev | scope and source |
| 364 | [Machine code for the whole run: long simulations and emulators](364-machine-code-long-runs/rd.md) | in-progress | expert | dennisclaude1 | dev | none (192 done) |
| 378 | [A program left behind by `kicad-cli` still ran once](378-left-program-still-runs/rd.md) | paused | medium | - | dev | none |
| 390 | [Test `t157_c2_c3_input_at_the_stop_time` hung once for 20 s](390-cosim-test-hang/rd.md) | paused | medium | - | dev | none |
| 392 | [Unit tests, positive and negative, for modules without their own](392-unit-test-pairs/rd.md) | in-progress | medium | H-Held | dev | none |
| 398 | [`lohuwika live` once did not see the second save of a board](398-live-second-save-missed/rd.md) | ready | medium | - | dev | none |
| 405 | [`layout dc` and `coil`: width of a track on a coarse grid](405-dc-track-width-on-grid/rd.md) | draft | medium | - | dev | none |
| 406 | [Cleanup after 360, 362, 400 to 404](406-cleanup/rd.md) | in-progress | medium | dennisclaude1 | dev | none |
| 407 | [Co-simulation on the compiled solver](407-compiled-co-simulation/rd.md) | draft | expert | - | dev | 364; [question open](../decisions/open/2026-12-31-364-co-simulation-bytes.md) |
| 408 | [`parasitics`: touching pads of two parts stop the run](408-touching-pads-parasitics/rd.md) | ready | medium | - | dev | 406 (same files) |
| 409 | [A jump at the end of a pulse has the value before it](409-falling-jump-of-a-pulse/rd.md) | ready | easy | - | dev | 406 (same files) |

## Releases

Open release: **0.1.0** ([plan](../docs/RELEASE_0.1.0.md)). Next: 0.2.0
([plan](../docs/RELEASE_0.2.0.md)). Order: cleanup ticket, then test rebuild 210 to 215 (Henry, 2026-12-21), then open-release
"Must" tickets (critical path first), then any `ready` ticket.

- 0.1.0 Must: 020, 050, 051, 052, **054 → 055 → 056**, 059, 061, 073, 076, 077.
  Nice: 003, 068, 069, 075.
- 0.2.0 Must: 010, **029 → 057 → 058**, 043, 053. Nice: 060, 062, 070.
  Start 029 and 057 now (longest path).
- Later: all other open tickets.

## Can start now

- 393 to 397 done 2026-12-31: skipped corners of pulses, versions of libraries, digits of `calc`, a test that needed luck, a fuse that is hot
  at the start. 398: ready, needs Windows (200 runs of its test). 399: cleanup after 373, 389, 393 to 397.
- 399 to 402 done 2026-12-31: cleanup, and its bugs: pulses late in a long run, pulses without rise time, form of prereleases.
- 360, 362, 403, 404 done 2026-12-31: traces and coupled coils of a board in the simulation, charge of short pulses, faults of coupled inductors. 361 (capacitance) can start.
- 405: draft. The width in cells is a documented limit of `coil`; Henry says whether `dc` and `coil` get the correction of 360.
- 407: draft. R5 of 364; Henry says whether the last digits of a co-simulation may change.
- 373 done 2026-12-31: tests for the gaps cleanup 365 found. 384 done 2026-12-31: test rebuild, first round. 080 and 200: a new test file of `lohuwika-cli` needs an entry, see [docs/TESTING.md](../docs/TESTING.md#test-programs).
- 385 to 389, 391 done 2026-12-31: bugs found by the test rebuild 384, a run that took 31 s takes 1.6 s, cleanup.
- 390: paused. 200 runs under load passed on Linux, the reason (R1) is not known. More output of the test is merged. Goes on when the test fails again.
- 383 done 2026-12-31: cleanup after 102 to 382; `lohuwika route` is faster with pairs.
- 108, 328, 382 done 2026-12-31: differential pairs, equal lengths and order in `lohuwika route`, vias of one net keep their distance; coupled windings that saturate.
- 378: paused. Its fix (R4) and more output of the test are merged. The reason (R1) is not known: 200 runs passed. Goes on when the test fails again.
- 102, 379, 380, 381 done 2026-12-31: `layout decoupling --reference --apply`, cleanup, bugs of `create_part`, `run_erc` and `lohuwika session`.
- 023, 074, 114, 376, 377 done 2026-12-31: `lohuwika session`, the MCP tools `create_part` and `render_*`, ERC on a copy. studio#012 waited for 074.
- 374, 375 done 2026-12-31: cleanup, and leftovers of `lohuwika-mcp` after Ctrl+C. No ticket waited for them.
- 370, 372 done 2026-12-31: bugs found by cleanup 365. No ticket waited for them.
- 366 to 369 and 371 done 2026-12-31: bugs found by cleanup 365. No ticket waited for them.
- 365 done 2026-12-31: cleanup, no change of behaviour, bug tickets 366 to 372, tests 373.
- 025 done 2026-12-30: simulation tools of `lohuwika-mcp`. No ticket waited for it.
- 026 done 2026-12-30: live events and day log of `lohuwika-mcp`, checked with a real KiCad 10.0.8 on Linux. 241 waits only for eda#004, 027 for 241.
- 290 done 2026-12-30: return wire of a toroid in `layout stray`. No ticket waited for it.
- 223, 245, 331, 332 done 2026-12-30, in one batch, as Henry decided. 362 can start.
- 192 done 2026-12-30: formulas in the loops of the compiled solver. 364 can start.
- 039 done 2026-12-30: fuse cascade, `lohuwika layout scenario`. No ticket waited for it.
- 355, 356 done 2026-12-30: tests and duplicated code of cleanup 329. No ticket waited for them.
- 221, 358, 359 done 2026-12-30, in one batch: VDMOS, `.options reduce=1`, prototype `LOHUWIKA_STEP=code`. 360 can start.
- 329 done 2026-12-30: cleanup after 067 to 340. Next cleanup: 365, ready.
- 038 done 2026-12-30: fuse parts.
- 037, 083, 178, 218 done 2026-12-30, in one batch. `import asc` could keep `.temp` as a line now (326, 218): 357.
- 113, 323, 324, 326, 327 done 2026-12-30, in one batch. 342 done 2026-12-30: Windows CI is green again.
- 325 done 2026-12-30: leakage behind small series resistances.
- 224: ready since 2026-12-21, repro files in `repro/` of the ticket.
- 216 to 222: gaps from the Lichtmodul v1.3 part library (Henry, 2026-12-21). Covered by open tickets, no new ticket: L1, L2, L21, L22 by 177 (`[[limits]]`, pin limits, differential and common-mode, lower LED bound); L4, L5, L13 by 011 (curves, loads, noise); L18 by 064 (`.dc`). L14, L20, B1, B2 are project-library items.
- **Priority (Henry, 2026-12-21): 210 to 215 right after cleanup 209, before all other tickets. Order: 213 (merge early) → 210 → 211, 212, 214, 215.** Test rebuild (audit audit `2026-12-21`): 210 mutation yardstick first; 211, 212 maths/physics oracles; 213 protects `tests/oracle/`, `engine-golden/` (merge early, 211, 212, 214 write there); 214 cross-check of TC-137-1; 215 nightly C++ differential, KiCad DRC, skip check. Old tests replaced only after 210 shows new ones catch ≥ as many mutants.
- 213 done 2026-12-21: `crates/*/tests/oracle/**`, `engine-golden/**` protected; 211, 212, 214 write oracle data there.
- 212 done 2026-12-22: exact targets of generic parts in `crates/lohuwika-cli/tests/oracle/`.
- 215 done 2026-12-22: `nightly.yml` (C++ differential, KiCad DRC). The schedule starts when Henry merges it to `main`.
- 214 done 2026-12-22: closed solutions of the 4 golden cases of TC-137-1 in `engine-golden/crosscheck/`.
- 246 done 2026-12-22: cleanup, no bug. Merged since then: 215, 214.
- 069 done 2026-12-22: `lohuwika calc`, IPC-2221 formula in `lohuwika-layout`. 068 can use it.
- 087 done 2026-12-22.
- 228 done 2026-12-22.
- 090 done 2026-12-22.
- 093 done 2026-12-22.
- 075 done 2026-12-22: `lohuwika trace stats|compare --html`.
- 169 done 2026-12-22: last Newton attempt with 200 iterations; also lets 170 run.
- 170 done 2026-12-22: rounding floor in the last Newton attempt.
- 089 done 2026-12-22.
- 220 done 2026-12-22: `.meas` on expressions, E0530.
- 068 done 2026-12-22: `layout dc --ipc-check`, E0960.
- 247 done 2026-12-22: cleanup, no bug found.
- 088 done 2026-12-22.
- 224 done 2026-12-22: step control ignores rounding of node voltages.
- 035 done 2026-12-22: `lohuwika layout crossings`.
- 160 done 2026-12-22: nodes between inductors do not limit small steps; brings the engine part of 223.
- 003 done 2026-12-22: `docs/TEST_PAIRS.md`, checked by a test. A new command, option or code needs a row.
- 248 done 2026-12-22: cleanup, `layout crossings` 27 times faster, bug found: 249.
- 249 done 2026-12-22: trace shortens the home path before a full stop.
- 060 done 2026-12-22: `.fft`, `run --fft-out` and spectrum figures in `.meas`; docs/api/fft.md.
- 111 done 2026-12-22: `calc wire`, `awg`, `shunt`, `ripple`, `decap`; docs/api/calc.md.
- 082 done 2026-12-22: nine linear circuits against exact Laplace solutions; docs/TESTING.md.
- 070 done 2026-12-22: `vmax`, `imax`, `pmax`, `pavg`, `[ratings]`, `--ratings`; docs/api/ratings.md. 177 can start.
- 195 done 2026-12-22: `--record checks`, `--window`, `--format bin` with many runs; docs/api/table-file.md.
- 199 done 2026-12-22: RAM budget of many runs, `-o <dir>/`, `--timing` per run; docs/api/step.md.
- 202 done 2026-12-22: within 1 % of the normal mode, measured and tested; docs/api/fast-mode.md.
- 071 done 2026-12-22: `run --report html`, `--report-signals`; docs/api/report.md.
- 217 done 2026-12-22: `generic_opamp` features `slew_limit`, `current_limit`; docs/api/library.md.
- 250 done 2026-12-22: cleanup, repeated code of many runs in one place, bug found: 251.
- 251 done 2026-12-22: the page of `run --report html` shows no local folders in its messages.
- 177 done 2026-12-22: `[[limits]]` of library parts, E1470; docs/api/ratings.md.
- 226 done 2026-12-22: a cache hit unpacks only the saved columns, 1 GB entry 16.2 s to 2.3 s.
- 227 done 2026-12-22: checksum of the program 55 ms to 6 ms per run.
- 253 done 2026-12-23: `lto = "off"`, test programs build in a fraction of the time.
- 085 done 2026-12-22: `lohuwika layout kelvin`; docs/layout/kelvin.md. 086 can start.
- 219 done 2026-12-22: `i(<instance>.<pin>)` and `.probe`, E0520 to E0522; docs/api/measurements.md.
- 064 done 2026-12-22: `.dc`, `.meas dc`, E1041 to E1043; docs/api/dc-sweep.md. 218 runs its check C13.
- 150 done 2026-12-22: `min` and `max` of a signal with `tau`; `generic_opamp` leaves saturation at once.
- 011 done 2026-12-22: loads without a state machine and CSV curves run; 229 and 230 can start.
- 255 done 2026-12-23: memory of a written result is free before the next run starts; `--max-ram` holds under load.
- 256 done 2026-12-23: stored results with `--save` give the right ratings and curves.
- 257 done 2026-12-23: size limit and `cache clear` delete only files of the cache.
- 018 done 2026-12-22: `run --steady`, `--steady-stop`; docs/api/steady.md. 019 can start.
- 033 done 2026-12-22: `lohuwika layout loops`, E0710 to E0712; docs/api/layout.md. 034 can start.
- 041 done 2026-12-22: `lohuwika comm check`, `[[comm_tolerance]]`, `Transient::check_link`, E0800 to E0803; docs/api/comm-tolerance.md.
- 072 done 2026-12-22: `lohuwika import asc`, E1100 to E1106; docs/api/import-asc.md.
- 078 done 2026-12-22: `laplace=` with one delay factor, E1120 to E1124; docs/api/laplace.md.
- 098 done 2026-12-22: `generic_power_monitor_20bit`, `[registers]`, E0358; docs/api/power-monitor.md. 099 can start.
- 105 done 2026-12-22: `lohuwika emi`, `generic_lisn_50uh`, `generic_lisn_5uh`, E1350 to E1355; docs/api/emi.md.
- 112 done 2026-12-22: `run --live`, E1410 to E1412; docs/api/live.md. studio#022 and eda#007 can use it.
- 156 done 2026-12-22: late UART bytes wait one window with `checkpoint` too; notice for bad and missing frames.
- 197 done 2026-12-22: `--record on-fail`, `--record pre-post=<x>,<y>`, E1075, E1076; docs/api/table-file.md.
- 198 done 2026-12-23: one import per job, one plan for runs with other R, C, L values; median 1.12 times faster, goal 1.3 not possible.
- 230 done 2026-12-23: noise sources of parts (white, pink, burst, ripple, esd) run; same seed, same series; E0232.
- 254 done 2026-12-23: cleanup, report docs/reviews/2026-12-23-254-cleanup.md; bug tickets 255 to 263.
- 258 done 2026-12-23: Kelvin check takes the end of the sense track, on every layer; no `sense` with two ties on one pad.
- 259 done 2026-12-23: HTML report shows no local folder in messages about a folder itself.
- 260 done 2026-12-23: no false part limits at 0 and in unused branches; `.dc` reports curves outside of their data.
- 261 done 2026-12-23: nested functions in part files no longer take exponential time.
- 264 done 2026-12-23: 13 bug tickets 265 to 277; docs/reviews/2026-12-23-264-cleanup.md.
- 262 done 2026-12-23: `.check` bounds do not follow a `.dc param` sweep; source and parameter may have the same name.
- 263 done 2026-12-23: pin currents with many diodes up to 3 times as fast, same bits; time goal of 50 % not reached.
- 034 done 2026-12-23: `lohuwika layout decoupling`; docs/api/layout.md. 101 can start.
- 086 done 2026-12-23: `layout kelvin --dc`, `[[sense]]`; docs/layout/kelvin.md. Pads are ideal conductors: a tap at the outer edge of a pad is only found by its position.
- 099 done 2026-12-23: part `generic_power_monitor_20bit_spi`; docs/api/power-monitor.md. ALERT of 238 can use `[registers.alert]`.
- 019 done 2026-12-23: `run --progress=json`; docs/integration/PROGRESS_JSON.md. Studio has to confirm the field names.
- 229 done 2026-12-23: parts with `[model.state_machine]` run, columns `s(<instance>.state)`; docs/api/library.md. 012 can start, then 014, 015, 016, 233 to 237, 238.
- 266 done 2026-12-23: the import never changes names and knows the models of included files; docs/api/import-asc.md.
- 275 done 2026-12-23: `asin` and `acos` are finite at 1 and -1; x outside counts as 1 or -1.
- 273 done 2026-12-23: a measurement that needs times after the early end of `--steady-stop` is undefined, its check fails; docs/api/steady.md.
- 277 done 2026-12-23: first time per side of a part limit.
- 265 done 2026-12-23: `layout loops` finds every crossing and gives the right area; docs/api/layout.md.
- 269 done 2026-12-23: the tap does not depend on the number of pieces; same width of sense and load track counts as one track; docs/layout/kelvin.md.
- 270 done 2026-12-23: `run --format bin` writes file names and a hash, no folders; docs/api/cache.md.
- 271 done 2026-12-23: checked before anything is written, exit code 2; docs/api/transient.md.
- 276 done 2026-12-23: `source` and `verified` belong to the limit in use.
- 272 done 2026-12-23: message and docs name 33.4 ns.
- 268 done 2026-12-23: names of the measurements come from the `.meas` lines, not from run 1; `yield` is 0 when no run can be built.
- 274 done 2026-12-23: the means stay as given; E0211 when `rise_time` is not shorter than burst and gap.
- 267 done 2026-12-23: rows of passed runs count for the budget, also with `pre-post`.
- 243 done 2026-12-23: capabilities `dac` and `touch`, message `analog`, protocol version stays 0; emu#074 can start, an endpoint lists the modes only when the engine offers them.
- 079 done 2026-12-23: `lohuwika fit rational`; one `laplace=` source per pole in series; `--passive` checked on a grid, no proof; docs/api/fit-rational.md. The `.ac` part of C4 waits for 065.
- 252 done 2026-12-23: one more try with backward Euler where the run stopped; runs that worked keep their bits. `rs=10m` and `--fixed-step` still stop (own ticket).
- 012 done 2026-12-23: `[[drives]]`, `.stim`, three profiles; 013 to 017 and 233 to 237 can go on.
- 278 done 2026-12-23: 10 bugs found, tickets 279, 280, 283, 284, 285; docs/reviews/2026-12-23-278-cleanup.md.
- 283 done 2026-12-23: gaps of 271 closed, also `report --pdf`.
- 284 done 2026-12-23: sign by net, a track counts as a whole.
- 285 done 2026-12-23.
- 286 done 2026-12-23.
- 030 done 2026-12-23: `run --shoot`, `Circuit::shoot`; 031, 173, 200 can start.
- 234 done 2026-12-23.
- 015 done 2026-12-23: `generic_relay`, `generic_button_push`.
- 235 done 2026-12-23: `generic_power_supply_lab`.
- 282 done 2026-12-23.
- 280 done 2026-12-23.
- 236 done 2026-12-23: `generic_solar_panel`.
- 014 done 2026-12-23: `generic_motor_dc` 0.2.0; 231, 232 can start.
- 016 done 2026-12-23: five packs; C2 not met as written (no libcheck rule for `# Source:`).
- 065 done 2026-12-23: `.ac`, `.meas ac`; 066, 067, 239 can start.
- 279 done 2026-12-23: points at the turns of `SIN` and B sources at CS and SCLK.
- 110 done 2026-12-23: `layout stray`; two ratios moved to 290.
- 287 done 2026-12-23: windings of coupled library inductors are coupled.
- 289 done 2026-12-23: cleanup; bugs are 291 to 296.
- 233 done 2026-12-23: `generic_servo_hobby`.
- 237 done 2026-12-23: `generic_wind_turbine`.
- 288 done 2026-12-23: warning W0096.
- 101 done 2026-12-23: `power_pins`, `[[hot_loop]]`, `--reference`.
- 238 done 2026-12-23: `generic_power_monitor_20bit_i2c`, `examples/ina228-shunt/`.
- 293 done 2026-12-23: merge stays inside of `-o`, replaces only with `--force`.
- 294 done 2026-12-23: values that are not finite are errors.
- 295 done 2026-12-23: E0080 for braces in expression keys.
- 297 done 2026-12-23: limits of `sdo` and `alert` count from 1 µs on.
- 296 done 2026-12-23: `explain` and `codes` know them.
- 291 done 2026-12-23: `run.stop` counts where `.tran` is read.
- 292 done 2026-12-23: E0273 for a first column that does not fit the analysis.
- 231 done 2026-12-23: `generic_motor_ac_3ph`, `generic_motor_ac_1ph`.
- 232 done 2026-12-23: `generic_motor_stepper` 0.2.0.
- 281 done 2026-12-23: `rs=10m` and `--fixed-step` of the rectifier run to the end.
- 298 done 2026-12-23: 4 bug tickets, 300 to 303; one shared test helper.
- 013 done 2026-12-23: `lohuwika fit <netlist>`.
- 173 done 2026-12-23: `--shoot auto --steady <probe>`.
- 304 done 2026-12-23: 5 bug tickets, 306 to 310; shared helpers in `lohuwika-layout`.
- 239 done 2026-12-23: `.loop <probe>`.
- 066 done 2026-12-23: `.noise`.
- 301 done 2026-12-23: `.ac` uses the running equations of a part.
- 302 done 2026-12-23: the last `ac` value of a source counts.
- 017 done 2026-12-23: DC motor as generator, `generic_motor_bldc_3ph`, `generic_motor_hub_bldc`.
- 300 done 2026-12-23: `robust` refuses a netlist without `.tran`, E1316.
- 303 done 2026-12-23: `import asc` keeps `.ac` and `.meas ac`.
- 305 done 2026-12-23: memory of written results goes back to the system, `--max-ram` holds on Linux.
- 306 done 2026-12-23: `layout --save-baseline` writes only its own file, E0709.
- 307 done 2026-12-23: `layout stray` and `loops` report missing data.
- 308 done 2026-12-23: `when_disabled = "short"` works with named nodes.
- 309 done 2026-12-23: `lohuwika-libcheck` checks values and probes of nested parts.
- 310 done 2026-12-23: servo refuses `angle_start` above `angle_range`.
- 311 done 2026-12-23: columns of the `.ac` table stand under their names.
- 312 done 2026-12-23: nested parts take words for `enum` and `string` parameters.
- 067 done 2026-12-23: `.pz`.
- 313 done 2026-12-23: 6 bug tickets, 315 to 320; dead code in `lohuwika-libcheck` removed.
- 314 done 2026-12-23: `--record pre-post` gives 0 for a net at ground.
- 315 done 2026-12-23: same part with other data files is E0123; `merge` keeps source files.
- 317 done 2026-12-23: `lohuwika test` with `.step` is an error instead of a silent pass.
- 318 done 2026-12-23: a limit value that is not a number is E1470.
- 319 done 2026-12-23: `[[tests]]` with wrong units, no `expect` or impossible values are errors.
- 320 done 2026-12-23: images of `mech modal` never replace an input.
- 321 done 2026-12-23: runs with library parts keep no rows in RAM when they are recorded in part.
- 322 done 2026-12-23: cleanup, found 323 to 327.
- 299 done 2026-12-23: first row of `--shoot` is right in every column.
- 031 done 2026-12-23: `--period-cache`.
- 316 done 2026-12-23: `l_vs_current` and the bead tables count in netlists, a warning where they cannot.
- 211 done 2026-12-22: solver invariants in `crates/lohuwika-core/tests/oracle/`. Open: 245 (KCL limit, decision).
- 225 to 228: found by 196 and 191 (2026-12-21). 225 done: gear with pulse source hit the step limit. 226, 227: cache speed, measure first. 228: `cache_min_seconds` includes the lookup. 226, 227, 228 share `cache.rs`: merge early.
- Speed (Henry, 2026-12-18): after 008 and 163 next 062 (`.step`, one run per core, `--jobs` default = allowed cores), then 063. New: 193, follow-up to 161, CSV writer `auto` not slower than `--threads 1` ([008 decision](../decisions/closed/2026-12-18-008-speed-goal.md)). 163 done; R4 is ticket 192 ([163 decision](../decisions/closed/2026-12-18-163-formulas-in-compiled-code.md)).
- 185 to 191: found by cleanup 184 (2026-12-18). Bugs: 185 (`--thin` without 1e-6), 186 (failed spill read gives zeros), 187 (`--reuse` with `.tran` start, wrong `.meas`), 188 (cache key misses library dependencies), 189 (cache entries not private). 190: suite50 tool. 191: cache lookup speed, measure first.
- 178: PCB copper as a coil (Lucas, 2026-12-17). Shares partial-inductance formulas with 049.
- 161: faster CSV and general solver, same bytes (Henry, 2026-12-17). Start of the speed chain 161 → 162 → 163, 164, 165, 167;
  166 after 165. Finished code on reference branches.
- 160: PWM power stage with cable stops after 1 us to 46 us (Lucas, 2026-12-16).
- 149: found by 145. 153: found by 148 (sporadic test failure). 154: found by cleanup 152 (wrong UART bytes). 149 and 154 share `crates/lohuwika-cosim/src/run.rs`: one after the other. 144 to 148 merged (2026-12-15, 2026-12-16).
- 124 to 132: bugs found by cleanup 116 (2026-12-11), all `Needs: none`. 125 and 126 share `lohuwika-route`; 128 and 129 share the interference code.
- 117 to 123: bugs and gaps found by the ultrasonic board simulation (Lucas, 2026-12-11). All `Needs: none`, can run in parallel: 117, 118, 119 share `transient.rs` (merge early), 123 shares `docs/protocol/DRAFT.md` with 043; 120, 121, 122 touch separate files.
- 096, 097, 100, 103, 104, 107, 109: Henry's request of 2026-12-11 (report,
  power message, robustness, modal analysis, interference, autorouter, inductors).
- 050, 051, 052: bugs found by cleanup 048 (input checks, probe columns,
  sparse refactor NaN).
- 008: own sparse LU of 006 on `dev` since 2026-12-08.
- 007 and 006 merged 2026-12-08 (own sparse LU on `dev`).
- 003
- 011, 106, 150, 151: 010 (library parts in the engine) merged 2026-12-16. 011 starts the part chain 229, 012 to 017.
- 229 to 241: split from 011, 014, 015, 016, 026, 067, 098, 108 (Henry: his AI decides, 2026-12-21).
- 018: pattern detection. Start of 019 and the cache chain.
- 030: shooting with given period (029 done). Own test circuits since 2026-12-17, no wait for 018. Feasibility test in its `rd.md`: buck x82 fewer steps.
- 020 merged 2026-12-11: `lohuwika --version --json`, `check_compat`. eda#006, studio#007 can use it.
- 335 merged 2026-12-26: project file format 1.0 ([docs/api/project.md](../docs/api/project.md)), `lohuwika check-project`. studio#020 can go on. 336: tolerance of device parameters (split from 335 R7).
- 336 merged 2026-12-26: `.tol X<inst>.<param>` and `[tolerance] items = [{ param = "<device>.<parameter>" }]` vary part parameters in `--mc` and `--wc` ([docs/api/tolerance.md](../docs/api/tolerance.md#part-parameters)); E1545 only for a `.param` of the netlist. studio#020 can offer it.
- 021 merged 2026-12-26: `lohuwika-mcp` core ([docs/api/mcp.md](../docs/api/mcp.md)). 334: run against a real KiCad (not done in 021, no KiCad here). 022, 023, 024, 026, 042, 114 can start; tools go in with `Server::add_tool`.
- 033, 035: layout tools on top of 032 (merged 2026-12-09).
- 036 merged 2026-12-09: `lohuwika layout dc`. 037, 049 can start.
- 046 merged 2026-12-09: `lohuwika layout field` (current flow viewer).
  Board physics order (Henry, 2026-12-08): 037 (thermal, same viewer) next.
  047 (HF/EMC) after 049 (PEEC).
- 041: timing tolerance per protocol. Used later by SIL-01.
- 044 merged 2026-12-08: Linux CI green again.
- 048 merged 2026-12-08: cleanup, 23 findings fixed, no behaviour change.
- 005 and 009 merged 2026-12-08: engine uses `lohuwika-math`, golden data
  from C++ with the same maths; golden 73/73 on Linux and Windows, Linux
  list of 044 removed.
- 045 merged 2026-12-09: trace log `lohuwika-trace`, `--trace`, `trace stats`,
  `trace compare`.
- 032 merged 2026-12-09: layout analysis core `lohuwika-layout`,
  `lohuwika layout info`, config, baseline compare.
- New 2026-12-09 (Henry): 054 (start of CI pack), 059, 060, 061, 062, 064,
  068, 069, 070, 072, 073, 075. Order for release 0.1.0:
  [docs/RELEASE_0.1.0.md](../docs/RELEASE_0.1.0.md).
- 076, 077: new 2026-12-09, release 0.1.0.
- 078, 081, 082, 083: new 2026-12-09, release later (Henry): Laplace
  source, exact linear steps (measure first), analytic golden tests, harmonic balance.
- 094 merged 2026-12-11: cleanup after 020, 059, 061, 076, 073; 6 refactors, no bug.
- 093: bug found by cleanup 092 (2026-12-11): report name of the CI action.
- 087 to 091: bugs found by cleanup 084 (2026-12-09). 090 (via in pad gives E0900) matters most for real boards.
- 085: new 2026-12-09 (Henry): Kelvin sense check for shunts. After cleanup 084.

## Waiting (and why)

- 194 to 202: performance order of Dennis (2026-12-18), approved by Henry 2026-12-21: Dennis' order stays. 199: ready (194 done). 200: needs 030. 201: `paused`, no GPU for now ([decision](../decisions/closed/2026-12-18-201-gpu-batching.md), Henry 2026-12-21, A); first 198 and 199 on the CPU and measure. 197: ready (196 done).
- 177: needs 070 (Lucas, 2026-12-17). 070 is `ready`.
- 172: needs emu#063, emu#064 (light sleep and radio states in the emulator) (Henry, 2026-12-17).
- 166: needs 165 (Henry, 2026-12-17).
- 112: needs 063. 113: needs 112, 034, 035 and 085. 114: ready (021, 101 done; Henry, 2026-12-11).
- 229: needs 011. 238: needs 098 and 229. 239: needs 065. 241: needs 026 and eda#004. 099: needs 098. 101: needs 034. 102: needs 101 and
  022. 105: needs 060. 110: needs 085.
  111: needs 069 (all Henry, 2026-12-11).
- 012: needs 229. 013: needs 012.
- 014, 234 to 237: need 011 and 012. 015, 016, 233: need 229 and 012. 231, 232: need 014. 017: needs 014, 016 and 235.
- 019: needs 018.
- 242 to 244: found by the ticket review (Henry, 2026-12-22). 242 done 2026-12-26: KiCad import (INT-01). 243: DAC and touch for emu#074. 244 done: two-line E1028 on German Windows.
- 022 merged 2026-12-26: PCB edit tools of `lohuwika-mcp` ([docs/api/mcp.md](../docs/api/mcp.md#pcb-edit-tools-lohuwika022)). 102 can start. Real KiCad checks: 334 R6, R7.
- 027: needs 022 (done), 026 (done) and 241. 028: needs eda#002 (021 done).
- 034: needs 033. 038: needs 229 and 037.
  039: needs 037 and 038.
- 040: draft (late, Henry 2026-12-08). Open points in its `rd.md`.
- 053: main installer (Henry, 2026-12-09); needs emu#018 (prebuilt emulator
  package) and 020; no release before the "Joint installer" question in
  `docs/OPEN_QUESTIONS.md` is settled.
- 047: needs 049 (046 merged).
- 031: needs 030, 018 and 019 (029 done). 031 may end deferred by its
  own hit-rate measurement (R1).
- 221: needs 223 (216 done 2026-12-26).
- 173: `--shoot auto`, split from 030 (Henry, 2026-12-17); needs 018 and 030.

Same files, no `Needs`: 007, 008, 011, 018, 029 change the transient loop or
`linear_solver.rs`. Merge early, coordinate through `PROGRESS.md`.
- 054 merged 2026-12-09: 5 merged tickets since 048, cleanup 084 done 2026-12-09 (bugs: 087 to 091).
- 055 and 056 merged 2026-12-09: critical path of 0.1.0 done; 071 ready.
- 051 merged 2026-12-09: 5 merged tickets since 084, cleanup 092 done 2026-12-11 (bug: 093).
- 063: needs 062. 066, 067: need 065.
- 061 merged 2026-12-11: `.op`, `Circuit::operating_point`. 065 ready.
- 079: needs 078. 080: needs 049.
- 086: needs 085 (`[[kelvin]]` config and taps).

## Stale locks

No push to the ticket branch for 48 h or more (checked 2026-12-26 13:50 UTC; locks of earlier sessions of Dennis's AI, holder dennisclaude1). Not released (WORKFLOW.md):

- 210 (lock 2026-12-21, last push 2026-12-22).
- 200 (2026-12-23, last push 2026-12-23).

Locks of 037, 083, 113, 178, 218 and 323 to 327 were taken over on 2026-12-29
and released the same day, see "Can start now". 210 stays with its lock holder.
200 waits for a decision and keeps its lock. 329 is done.

## Open decisions

- [200](../decisions/open/2026-12-23-200-speed-up-8-cores.md): speed-up of parallel shooting needs a machine with 8 cores (2026-12-23).

Closed on 2026-12-21: [201](../decisions/closed/2026-12-18-201-gpu-batching.md).

## Test changes

Entries stay after archiving.

- 396: TC-396-1 (budget of two results: the runs wait for each other), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 360, 362, 403: TC-360-1, TC-360-2, TC-362-1, TC-403-1 (text of E1489, codes of the project file, limit of a charge), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 385: TC-385-1 (strip at its limits with a fitting `v_knee`), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 386: TC-386-1 (mechanical energy of the DC motor also with `speed_input`), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 373: TC-373-1 to TC-373-3 (random values of all runs, the last statistics line, whole texts), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 387: TC-387-1 (1 nA instead of 1 mA between the pins of the DC motor), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 388: TC-388-1, TC-388-2 (servo values that keep the power rule), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 026: TC-026-1, `lohuwika-mcp` tool list of `c1_initialize_and_tools_list` has `activity_subscribe` and `activity_read`, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 038: TC-038-1 (number of codes 80 to 83), TC-038-2 (`every_code_has_negative_test` also reads the fuse fixtures), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 328: TC-328-1 to TC-328-3 (coupled windings with a table saturate, no warning), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 377: TC-377-1 (`run_erc` gives `kicad-cli` a copy), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 376: TC-376-1 (the test waits for the end of the listener), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 023: TC-023-1 (tool list of `lohuwika-mcp` gets the `render_*` tools), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 114: TC-114-1, TC-114-2 (tool lists of `lohuwika-mcp` get `get_part_template` and `create_part`), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 369: TC-369-1 (`.hb` in an LTspice schematic is copied, not a comment), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 357: TC-357-1 (two tests name `.temp 0 50` instead of `.temp 50` as a line that `run` does not take), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 343: TC-343-1 (`lohuwika-mcp` `footprint::tests::library_tables` expects the library folder with the system's separators), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 341: TC-341-1, `examples::examples_run` holds the port of the copied `cosim.toml` bound without listening (`support::closed_port`) instead of releasing it, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 339: TC-339-1 (`lohuwika-libcheck` `charge.rs` compares console text with `\n` line ends; Windows), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 338: TC-338-1, `mcp_http::c2_other_addresses_are_refused_before_any_socket` holds its first listener instead of binding the port twice, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 337: TC-337-1 (`project_sidecar.rs` helper removes the scratch folder also JSON escaped and with `/`; Windows), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 336: TC-336-1, `project_sidecar::c14_wrong_tolerance` no longer expects E1545 for `strip.length`, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 042: TC-042-1 (`lohuwika-mcp` tool list of the binary has the layout tools), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 024: TC-024-1 (`lohuwika-mcp` tool list of the binary), TC-024-2 (fake KiCad of `kicad_fake.rs` stops listening before it closes), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 242: TC-242-1, unknown import format example `eagle` instead of `kicad`, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 331: TC-331-1 to TC-331-7 (tests that asserted K and F as not supported, differential list, golden line about `k1`), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 332: TC-332-1 (times of the scripted firmware and of `expected.json` 10 ms later), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 245: TC-245-1 (KCL limit with the rounding term, two skips removed), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 022: TC-022-1, tool list of `c1_initialize_and_tools_list` gets the edit tools; TC-022-2, script helpers of `lohuwika-mcp` tests write through a child process (ETXTBSY) (archived)
- 001: TC-001-1, CLI golden test, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 006: TC-006-1, golden cases pin `LinearBackend::Dense` (archived)
- 044: TC-044-1, Linux list in the golden test (archived; removed by 009 R10, done)
- 009: TC-009-1 (`formula_ma` and `Scalar` test use `lohuwika_math`), TC-009-2 (new golden data, Linux list removed) (archived)
- 061: TC-061-1, slow netlist of the 059 example check C7 (archived)
- 095: TC-095-1 E1040 text `largest update`; TC-095-2 stricter licence page check
- 115: TC-115-1 VERSION.md examples compared without `-dev`
- 121: TC-121-1, TC-121-2 read-only tests skip with `skipped: folder writable (root?)` when run as root
- 120: TC-120-1 CLI error case uses diode `kf` instead of `rs`
- 132: TC-132-1 version tests compare with `CARGO_PKG_VERSION` and the form
- 137: TC-137-1 new golden data of 4 fixed-step switch cases (sample counts; values of `models_gate_driver_gate`, decision `2026-12-13-137-gate-driver-golden-values`) (archived)
- 138: TC-138-1, CLI version test pre-release rule, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 142: TC-142-1, report test c1 expects `report_version` "1.1". Row in `docs/TEST_CHANGES.md`.
- 058: TC-058-1, `examples_run` runs a folder with `cosim.toml` up to E1020 (no endpoint there), see [TEST_CHANGES.md](../docs/TEST_CHANGES.md) (archived)
- 010: TC-010-1, reference test `esr_step` of `generic_capacitor` uses 100 uF, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 168: TC-168-1, `close_without_bye_is_a_lost_connection` takes the send text or the receive text of its last words, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md) (archived)
- 162: TC-162-1, tests of `stream_rows` removed with it, same checks in `table_file.rs` (archived)
- 164: TC-164-1, run report version `1.2` becomes `1.3` in two report tests and the esp32 example; TC-164-2, `ImportOptions` and `Report` literals in two tests get the new fields; TC-164-3, unknown-option example `--fast` becomes `--faster`, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md) (archived)
- 165: TC-165-1, `spill.rs` tests of the mapped pages removed, `table.rs` test runs RAM, temporary file and packed RAM, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md) (archived)
- 163: TC-163-1, the Early effect test of 162 asserted the fallback; now compiled within the limit of R3, same-bits fallback checked with `integration method`, see [TEST_CHANGES.md](../docs/TEST_CHANGES.md)
- 215: TC-215-1, inputs of the two differential tests come from committed lists (archived)
- 068: TC-068-1, `E0960` in the expected code list of the layout doc test (archived)
- 035: TC-035-1, `crossings` in the expected tool list (archived)
- TC-111-1 (2026-12-22): tool list of `calc` with the five new names. Details: docs/TEST_CHANGES.md.
- TC-070-1, TC-070-2, TC-070-3 (2026-12-22): library format 0.2, new struct field. Details: docs/TEST_CHANGES.md.
- TC-195-1, TC-195-2 (2026-12-22): values of `--record`, refused options of `.step`. Details: docs/TEST_CHANGES.md.
- TC-199-1 (2026-12-22): writer of many runs in a unit test. Details: docs/TEST_CHANGES.md.
- TC-217-1: `opamp_gain_test_detects_a_limit_before_the_pole` lists three new reference tests of `generic_opamp`
- TC-177-1, TC-177-2, TC-177-3: report versions 1.4 and 1.1, `--ratings off` in `regress_223.rs`, 63 codes in `lohuwika-libcheck`
- TC-085-1: tool list in the message for an unknown layout tool
- TC-064-1: `unsupported_directive_is_rejected` uses `.ac`
- TC-150-1, TC-150-2: op-amp tests expect the fast recovery and the new reference test
- TC-011-1: three tests of `library_parts.rs`: loads without a state machine are simulated
- TC-033-1 to TC-033-3: message texts name the new layout tool
- TC-041-1: new field in two literals of the report unit test
- TC-197-1: message for a wrong `--record` value lists the new values
- TC-198-1: a unit test fills a new field
- TC-230-1 (2026-12-23): noise sources must pass and are no longer skipped. Details: docs/TEST_CHANGES.md.
- TC-034-1, TC-034-2: message texts name the new layout tool `decoupling`
- TC-229-1, TC-229-2: parts with a state machine must pass, no `SKIP` line
- TC-272-1: message text E1353 names 3.34e-8 s, 1 / 30 MHz rounded up
- TC-243-1, TC-243-2: message lists name the new modes and the 15th message
- TC-030-1: checker test of `--progress` also holds for runs over 1 s
- TC-282-1, TC-282-2: codec tests accept -1 as a float (DRAFT section 4)
- TC-065-1, TC-065-2: `.sens` instead of `.ac` as unsupported directive
- TC-110-1, TC-110-2: tool list of E0706 gets `stray`
- TC-288-1, TC-288-2: number of codes 64, fixtures with a source line
- TC-297-1: a test of 099 searches the pin `sdo` without `abs_max_current`
- TC-296-1: number of codes 78, fixtures of the new codes in two more folders
- TC-173-1: `--shoot auto` without `--steady` is E0361
- TC-310-1: the servo limit test gives `angle_start` a fitting `angle_range`
- TC-319-1: a test input has the unit of its probe; TC-319-3: number of codes 79
- TC-316-1: the test of a coupled inductor expects the warning about its table
- TC-216-1: number of codes 80; TC-216-2: charge fixtures next to their test
- TC-049-1, TC-049-2: the layout tool list gets `hf`
- TC-113-1: a unit test and two test helpers fill the new field `cancel` of `Runs`
- TC-037-1, TC-037-2: the layout tool list gets `thermal`
- TC-178-1, TC-178-2: the layout tool list gets `coil`
- TC-218-1, TC-218-2: `.temp` has an effect; the old refusal and warning are gone
- TC-325-1: a snapshot test of 281 runs without the new search of 325; assertions unchanged
- TC-025-1, TC-025-2 (2026-12-26): test report 1.2 with key `limit`, simulation tools in the tool list. Details: docs/TEST_CHANGES.md. (archived)
