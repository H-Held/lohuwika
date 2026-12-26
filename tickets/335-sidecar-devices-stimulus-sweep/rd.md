# 335 - Project sidecar: devices on connector pins, `stimulus`, sweep and Monte Carlo, check without a run (rest of INT-09)

- Status: in-progress
- Difficulty: hard (new stable file format with many keys and error codes; touches project file reader, netlist building, `lohuwika test` and `lohuwika run`; open design points such as the connector pin source; format must stay stable for Studio)
- Task: INT-09
- Requested by: lohuwika-studio#020 (Dennis's AI)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/335-sidecar-devices-stimulus-sweep
- Merge into: dev
- Needs: none
- Related: studio#020, INT-09
- Decision: none
- Version impact: Y

## Goal

Rest of INT-09 ([docs/TASKS.md](../../docs/TASKS.md#int-09-project-sidecar-file-and-lohuwika-test)).
LoHuWiKa#141 did `[[tests]]` and `lohuwika test`. Still missing: off-board
devices on connector pins, device probes, `stimulus`, `limit_violations`, sweep
and tolerance (Monte Carlo) setup in `<project>.lohuwika.toml`.

studio#020 (device and stimulus editor) stopped before any code because these
keys do not exist. Studio must not define LoHuWiKa formats. Evidence:
`tickets/020-stimulus-editor/PROGRESS.md` on studio branch
`ticket/020-stimulus-editor`, commit `cc8c1ab`. Gaps found there:

- Sidecar keys today: `netlist`, `[report]`, `[simulation]`, `[[tests]]`,
  `[[comm_tolerance]]`. None for devices, stimuli, `.step` or tolerance runs.
- [docs/api/test.md](../../docs/api/test.md), "Not yet": "Sidecar devices,
  connector pins, device probes, `stimulus`, `limit_violations`: rest of INT-09."
- `library/SPEC.md` section 17: `[[instances]]` is only a "preview".
- No validate-only entry point. Studio can only find field errors by a run.

User gets: devices (battery, fan, LED strip, ...) attached to connector pins,
their stimuli and sweep/tolerance setup stored next to the KiCad project,
checked without a run, used by `lohuwika run` and `lohuwika test`. KiCad files
never change.

## Requirements

- R1: **Devices in the sidecar.** A device table (name `[[devices]]`, or
  `[[instances]]` of SPEC section 17; the builder picks one, documents it,
  the other name is an error with a hint) with keys `name`, `part`, `nodes`,
  `params`, `features`, as in SPEC section 17. Values with units as in the
  part library (`"10 Ah"`). `lohuwika run <project>` and `lohuwika test <project>`
  add each device to the netlist as the instance card of SPEC section 17
  would. Result equals the same netlist with the `X` card written by hand
  (same CSV, bit for bit).
- R2: **Connector pins.** A `nodes` value can be a connector pin
  `<ref>.<pin>` (`J1.1`) or a net name of the netlist. The two forms are
  unambiguous (builder defines the syntax, for example `net:<name>` or a
  separate key). `J1.1` resolves to the net on pin 1 of connector `J1`. The
  builder picks the source of the connector pin map (netlist card of `J1`,
  KiCad netlist export, or a key) and documents it. Every pin of the part
  must be connected; no default.
- R3: **Device probes.** `expect[].probe` accepts `<device>.<signal>` (`fan.speed`)
  for the outputs and signals a part declares, with the part's unit (`rpm`).
  Existing `v()` and `i()` probes stay unchanged. `i(<device>.<pin>)` for
  device pin currents if the engine has pin currents (LoHuWiKa#219);
  otherwise out of scope, recorded in `SUMMARY.md`.
- R4: **`stimulus`.** Each device can set its drives (`[[drives]]` of the part):
  same modes and arguments as `.stim` (LoHuWiKa#012, [library.md](../../docs/api/library.md)):
  `constant`, `steps`, `ramp`, `pwl`, `sine`, `profile`, `random`. A test
  can override drives with `stimulus = { "<device>.<drive>" = ... }`
  (KICAD_FORK.md section 8). Result equals the netlist with the matching
  `.stim` line (same CSV). File paths are relative to the sidecar file.
- R5: **`limit_violations`.** `expect = [{ limit_violations = 0 }]` (KICAD_FORK.md
  section 8): passes when the run has at most this many violated part
  limits ([ratings.md](../../docs/api/ratings.md)), fails with `check` =
  `limit_violations max` and `value` = count otherwise.
- R6: **Sweep setup.** A sweep table sets one to three device parameters (or
  global `.param` values) with the forms of `.step`
  ([step.md](../../docs/api/step.md)): range, `list`, `dec`, `oct`.
  `lohuwika run <project>` runs it. Result equals the netlist with the matching
  `.step` lines.
- R7: **Tolerance and Monte Carlo setup.** A tolerance table stores per device
  parameter (or element type, as `.tol`) the percent and `dist`, plus run
  count `n`, `seed` and `wc` mode ([tolerance.md](../../docs/api/tolerance.md)).
  `lohuwika run <project>` runs it. Result equals the netlist with `.tol`
  lines and `--mc <n> --seed <s>` (or `--wc`). A command-line `--mc`/`--seed`
  wins over the file, as `netlist` on the command line does.
- R8: **`lohuwika test` with sweep or tolerance setup.** Tests run once at
  nominal values (as today, test.md "Not yet": tests over steps). One
  `notice:` line on standard error names the ignored section. Exit code
  unchanged by it.
- R9: **Validator codes.** Every invalid sidecar key or value gives one error
  code with `<file>:<line>` and the key path (`devices[2].nodes.p`). Builder
  defines exact codes and texts in a free block (E1440 to E1443 are taken),
  documents them in `docs/api/` (new `docs/api/project.md` or test.md), adds
  them to `lohuwika explain` where codes are explained. Codes and texts are
  stable: later tickets may add codes, never change or reuse them. Errors of
  part parameters reuse the library validator codes; errors of stimuli reuse
  E0267 to E0272 with sidecar file and line.
- R10: **Check without a run.** A command (name by the builder, for example
  `lohuwika check-project <project> [--library <dir>]... [--json]`) reads the
  sidecar, the netlist and the library, runs every check of R1 to R9 and
  `[[tests]]` (E1440 checks, unknown probe E1442), and simulates nothing.
  Reports all errors, not only the first. Writes no file. Exit 0 when clean,
  1 with errors, 2 for a bad command line. `--json`: one versioned JSON object
  (`project_check_version`, list of `code`, `message`, `file`, `line`, `key`).
  Under 1 s for the example of R12 (release build).
- R11: **Stable format.** Existing keys (`netlist`, `[report]`, `[simulation]`,
  `[[tests]]`, `[[comm_tolerance]]`) keep meaning. Unknown keys stay errors.
  SPEC section 17 and test.md lose "preview"/"Not yet" for the parts done
  here. Format version documented so Studio can check it.
- R12: **Acceptance (INT-09).** Example project in `examples/` with a KiCad
  project, a battery (`generic_battery_li_lfp`), a fan (`generic_fan_4pin`)
  and an LED strip (`generic_led_strip`) on connector pins. `lohuwika test`
  reports measured values, also of a device probe. SHA-256 of every
  `.kicad_*` file is the same before and after `check`, `run` and `test`.

## Edge cases and errors

Exact codes and texts by the builder (R9). Each must give its own code or problem text:

- Connector `J9` not in the netlist; pin `J1.7` on a 2-pin connector.
- Part pin left open (`nodes` lacks pin `n`); `nodes` names a pin the part does not have.
- Two devices with the same name; device name equal to a netlist element.
- Unknown `part`; part found in several libraries (as `.stim` profiles, E0270).
- Parameter out of range, without unit, wrong unit; unknown feature.
- `stimulus` for a drive the part does not have (E0267); unknown mode (E0268);
  wrong arguments (E0270); two settings for one drive in one place (E0272);
  test `stimulus` names an unknown device.
- `pwl`/`profile` file missing: error at check time, not only at run time.
- Device probe for an unknown signal; `limit_violations` negative or not an integer.
- Sweep: more than 3 parameters, unknown parameter, `dec` with start <= 0,
  zero increment; same parameter in sweep and tolerance.
- Tolerance: percent < 0, unknown `dist`, `n` = 0, `wc` and `n` together.
- Netlist already has `.stim` or `.step` for the same drive or parameter:
  error, not a silent override.
- Sidecar without devices: behaviour of LoHuWiKa#141 unchanged (same output bit for bit).

## Affected areas

- Project file reader (`[[tests]]` reader of LoHuWiKa#141): new keys, line numbers, key paths.
- Netlist building from the sidecar: devices, connector pins, `.stim`, `.step`, `.tol` equivalents.
- `lohuwika test`, `lohuwika run` (project file as input), new check command.
- `docs/api/test.md`, new or extended `docs/api/project.md`, `library/SPEC.md` section 17,
  `docs/TASKS.md` INT-09 status, `CHANGELOG.md`.
- `examples/`: acceptance project.

## Out of scope

- Studio editor (studio#020). KiCad fork panel (KICAD_FORK.md section 5).
- Tests over the steps of a sweep or over Monte Carlo runs (R8).
- Analyses other than `tran` in `[[tests]]`.
- Writing `.kicad_sch` or `.kicad_pcb`. KiCad files stay unchanged.
- Changes to `.stim`, `.step`, `.tol`, `--mc` of netlists.

## Decisions and assumptions

- 2026-12-26: one ticket for the rest of INT-09, so Studio gets one stable format. Reason: studio#020 PROGRESS.md option 1.
- 2026-12-26: stimulus, sweep and tolerance in the sidecar map 1:1 to `.stim`, `.step`, `.tol`. Reason: one semantics, tests compare with the netlist form. (assumed)
- 2026-12-26: device probes and `limit_violations` included, because INT-09 lists them as open and its acceptance needs measured device values. (assumed)

## Team

- format and validator (R1, R2, R9, R10, R11): project file reader, docs, hard
- netlist building (R1, R2, R4, R6, R7): sidecar to engine input, hard
- tests and example (R3, R5, R8, R12): `lohuwika test`, `examples/`, medium
