# 177 - Parts report use outside their defined range (damage, malfunction) as an error

- Status: blocked
- Difficulty: hard (part format, check in the time loop, start-up without false alarms)
- Task: LIB-03, ENG-15 (part: limits declared by the part, no derating)
- Requested by: Lucas
- Locked by: none
- Base: dev
- Branch: ticket/177-part-limit-errors
- Merge into: dev
- Needs: 070: rating check in the time loop, violation table and `--ratings` on `dev`
- Related: 010 (library parts in the engine), 038 (fuses), 063, 071 (HTML report)
- Decision: none
- Version impact: Y

## Goal

A part knows its own range. When the circuit drives it outside, the part says
so: damaged, or no longer working correctly. The run then ends with an error,
not with a result that looks fine. 070 gives simple ratings
(`vmax`, `imax`, `pmax`); this ticket adds limits the part itself declares,
with effect and condition.

## Requirements

- R1: Part format: optional `[[limits]]` in `library/SPEC.md` and
  `library/schema/`. Additive, old files stay valid.

  | Key | Meaning |
  |---|---|
  | `name` | required, unique in the part |
  | `effect` | required: `damage` (part may be destroyed) or `malfunction` (part works outside its specified function) |
  | `value` | required: expression over pins, parameters and signals (SPEC section 15), e.g. `V(vdd, gnd)`, `I(out)` |
  | `unit` | required: unit of `value`, e.g. `V`, `A`, `W` |
  | `min`, `max` | at least one, same unit. Parameter expressions allowed |
  | `when` | optional condition; limit checked only while it is true (e.g. enable pin high) |
  | `min_time` | optional, default 0 s: violation counts only after this uninterrupted time |
  | `message` | optional short text for the user |

- R2: The pin keys `abs_max_voltage`, `abs_min_voltage`, `abs_max_current`
  (SPEC section 6, until now read but not checked) are checked as limits with
  effect `damage`, names `<pin>.abs_max_voltage` and so on, with the
  `reference` rule of SPEC section 6.
- R3: Checked at every accepted time step of `.tran` and at the solution of
  `.op`. Per limit: first time, worst value with time, total time outside.
  Stored in the 070 violation data, with the columns `effect` and `name` added.
- R4: Error is the default. Any violated limit from R1 or R2: the run goes on
  to the end, all results are written, then one line per violated limit on
  stderr, sorted by first time, and exit 3:
  `error E1470: <instance> (<part id>): damage: <name>: <worst> above max <max>, first at <time>`
  (`malfunction` instead of `damage`; `below min <min>` for the lower limit).
  `message` follows after `: ` if set.
- R5: `--ratings` of 070 applies: not given or `strict`: as R4. `warn`: same
  lines with `warning W1470:` and exit unchanged. `off`: no check.
  Ratings typed in the netlist (`vmax=` ...) keep the default of 070.
- R6: JSON report and `lohuwika test`: list `limits` with the fields of R3;
  a violated limit fails the test (unless `--ratings warn` or `off`).
- R7: Generic parts get limits where the values already have a source in the
  part file: at least LDO (input voltage max: `damage`; input too low for
  regulation while enabled: `malfunction`), one MOSFET, one diode, one
  capacitor (voltage, reverse polarity for the electrolytic type: new part
  `generic_capacitor_electrolytic`). Values are
  generic estimates, no copied datasheet text.
- R8: The check only reads the solution. Waveforms are identical with and
  without it. Cost: at most 3 % run time on a netlist with 50 limits, 0 %
  (within noise) without limits. Benchmark in `SUMMARY.md`.

## Edge cases and errors

- Value exactly at the limit: no violation.
- Supply ramps up from 0 V: no `malfunction` before `when` is true and
  `min_time` has passed.
- Several violations of one limit: one line, worst value.
- Two instances of the same part: one line per instance. Part inside a
  subcircuit: hierarchical name (`X1.U2`).
- Run stops early with a solver error: solver error stays the exit reason;
  violations found so far are printed before it.
- Limit without `min` and `max`: libcheck `error E1471: <part>: limit '<name>' needs min or max`.
- `min` > `max`: `error E1472: <part>: limit '<name>': min must not be above max`.
- Unknown `effect`: existing E0007. Unknown pin in `value`: existing error for
  unknown names in expressions, unchanged.

## Affected areas

- `library/SPEC.md`, `library/schema/`, `library/parts/`, `library/tests/`:
  format, limits, fixtures.
- `crates/lohuwika-libformat/`: read and check `[[limits]]`, codes.
- `crates/lohuwika-spice/src/parts/`: pass limits to the engine.
- `crates/lohuwika-core/`: evaluate at accepted steps, also in the compiled
  solver (162) or with its documented fallback.
- `crates/lohuwika-cli/`: output, exit code, reports. `docs/api/library.md`,
  `docs/TASKS.md`, `CHANGELOG.md`.

## Out of scope

- Behaviour after damage (part fails open or short). Fuses: 038.
- Derating over temperature (rest of LIB-03).
- Display in Studio (own ticket there; data comes from R6).

## Decisions and assumptions

- 2026-12-17: Lucas: parts may report use outside the defined range, for
  example damage or malfunction; reported as an error.
- 2026-12-17: Error by default, 070 only warns by default: the part author
  declared the limit, so a violation is a design error. Changes the exit code
  for circuits that violate `abs_max_*` today without notice. (assumed)
- 2026-12-17: Run continues to the end: the user sees all violations and the
  waveforms. (assumed)
- 2026-12-17: codes E1470 to E1479 and W1470 to W1479 (assumed, free on `dev`).
- 2026-12-21: `generic_capacitor` has no electrolytic type or polarity; C19 uses a new part with reverse limit 1 V (assumed).
