# 335 - Project sidecar: devices on connector pins, `stimulus`, sweep and Monte Carlo, check without a run - Eval

## Setup

```sh
cargo build --workspace --release
L=library            # part library of this repository
E=examples/<acceptance project of R12>
```

`<check>` below is the check command of R10, `<code>` the code the builder
defines for the case (R9). Each negative check records the exact code and text
in the test.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `lohuwika run` on a sidecar with one `generic_led_strip` device on nets; same with the `X` card written into the netlist | both CSV files identical byte for byte |
| C2 | R1 | negative | device with unknown `part`; second device with the same `name` | exact `<code>` and text with `<file>:<line>` and key path each; no simulation; no output file |
| C3 | R2 | positive | device `nodes = { p = "J1.1", n = "J1.2" }` | same CSV as with the net names on pins 1 and 2 of `J1` |
| C4 | R2 | negative | `J9.1` (no `J9`), `J1.7` (2-pin `J1`), pin `n` missing, unknown part pin | each its own exact code and text; exit 1; no file written |
| C5 | R3 | positive | test with `{ probe = "fan.speed", at = "2 s", min = "1500 rpm" }` | `pass`; JSON `failure` null; with min raised above the value: `fail`, `unit` `rpm`, value equals CSV column |
| C6 | R3 | negative | `fan.nosuch`; `fan.speed` with `min = "12 V"` | E1442 (status `error`) or the defined code; unit error text names `rpm`; other tests run |
| C7 | R4 | positive | device drive `steps` in the sidecar; same drive as `.stim` line in the netlist | CSV identical; test-level `stimulus` override gives the CSV of the override `.stim` |
| C8 | R4 | negative | unknown drive, mode `wobble`, `constant 1 2`, drive set twice, `pwl` file missing, override for unknown device | E0267, E0268, E0270, E0272 with sidecar file and line; missing file and unknown device: exact defined codes |
| C9 | R5 | positive | `{ limit_violations = 0 }` on a run without violations; `= 1` on a run with one | both `pass` |
| C10 | R5 | negative | run with 2 violations and `limit_violations = 0`; `limit_violations = -1`; `= "x"` | first: `fail`, `check` `limit_violations max`, `value` 2; others: exact defined code, no run |
| C11 | R6 | positive | sweep of one device parameter, `list` and range form | `lohuwika run <project>` output equals netlist with the matching `.step` line |
| C12 | R6 | negative | 4 parameters; unknown parameter; `dec` start 0; increment 0; netlist `.step` on the same parameter | exact defined codes and texts; no run |
| C13 | R7 | positive | tolerance setup `n = 100`, `seed = 1`; same as `.tol` + `--mc 100 --seed 1`; then `--mc 10` on the command line | first two outputs identical; command line wins (10 runs) |
| C14 | R7 | negative | percent `-1`; `dist = "flat"`; `n = 0`; `wc` with `n`; parameter in sweep and tolerance | exact defined codes and texts; no run |
| C15 | R8 | positive | `lohuwika test` on a sidecar with sweep and tolerance | tests run once at nominal; one `notice:` line naming the section on standard error; exit code as without the sections |
| C16 | R8 | negative | same sidecar with a failing test | exit 3; still exactly one `notice:` line; standard output JSON valid (`--json`) |
| C17 | R9 | positive | list of all new codes in `docs/api/` | every code has text, cause, fix; every code is hit by at least one test; `lohuwika explain <code>` works where explain exists |
| C18 | R9 | negative | grep existing codes | no new code reuses a code of `docs/api/` before this ticket; E1440 to E1443 texts unchanged |
| C19 | R10 | positive | `<check> $E` on the clean example, also `--json` | exit 0; JSON `project_check_version` and empty list; no file created (directory listing before and after equal); under 1 s release |
| C20 | R10 | negative | sidecar with 3 different errors (connector, stimulus, test probe) | exit 1; all 3 reported with `code`, `file`, `line`, `key`; nothing simulated (no output folder, run time under 1 s) |
| C21 | R10 | negative | `<check>` with unknown option; with a missing file | exit 2 for the option; E1303 for the missing file |
| C22 | R11 | positive | all project files under `examples/` and `crates/*/tests/data` of LoHuWiKa#141 | `lohuwika test` output unchanged bit for bit before and after the ticket |
| C23 | R11 | negative | unknown key in a device, in a stimulus, in sweep, in tolerance; the not chosen table name (`[[instances]]` or `[[devices]]`) | exact defined code, text names the key; the other name gives a hint to the chosen one |
| C24 | R12 | positive | `sha256sum $E/*.kicad_*`; `<check>`, `lohuwika run`, `lohuwika test --json` on `$E`; `sha256sum` again | hashes equal; tests `pass` with measured values incl. a device probe |
| C25 | R12 | negative | example with battery pin `-` left open | exact open-pin code; KiCad hashes still equal |

## Required tests

- New tests of this ticket (all checks above as automated tests).
- Existing tests of `lohuwika test` (LoHuWiKa#141), `.stim` (LoHuWiKa#012), `.step` (LoHuWiKa#062), `--mc`/`.tol` (LoHuWiKa#063).
- `all` before the merge (WORKFLOW.md "Before a merge").

## Done when

- All checks and required tests pass.
- `docs/api/test.md` "Not yet" and SPEC section 17 "preview" updated; INT-09 status in `docs/TASKS.md` updated.
