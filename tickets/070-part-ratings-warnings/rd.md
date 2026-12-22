# 070 - Part ratings: voltage, current, power limits and violation count

- Status: in-progress
- Difficulty: hard (part format change, per-element limit check in the time loop, derating)
- Task: ENG-15, LIB-03 (part: max values, no pin-pair derating curves)
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/070-part-ratings
- Merge into: dev
- Needs: none
- Related: 010 (library parts in engine: limits of library parts apply once 010 is merged), 054, 063
- Decision: none
- Version impact: Y

## Goal

A simulation that "works" but overloads a part is a failed design. Report
every part used above its rating, with time and value.

## Requirements

- R1: Element parameters `vmax=`, `imax=`, `pmax=` on R, C, L, D, Q, M and
  sources in the netlist. Part format field `[ratings]` with the same keys
  in `library/SPEC.md` and `library/schema/` (`format_version` MINOR + 1).
- R2: During transient: per element check of |v|, |i| and instantaneous p
  against the limits. Count violations, keep first time, worst value, total
  time above limit.
- R3: End of run: table `element | quantity | limit | worst | at | time above` on stderr.
- R4: `--ratings strict`: exit 3 if any violation, last line
  `error E1090: <n> rating violations`. Default `--ratings warn`: exit
  unchanged. `--ratings off`: no check.
- R5: Power: optional `pavg=` for average power over the run (resistors heat slowly).

## Edge cases and errors

- Negative or zero limit: `error E1091: <element>: <key> must be > 0`, exit 1.
- Limit on element type that does not support it (`imax` on capacitor allowed, `pmax` on ideal source allowed): no error; unknown key: existing parameter error unchanged.

## Affected areas

- `crates/lohuwika-spice/` (parameters), `crates/lohuwika-libformat/`, `library/SPEC.md`, `library/schema/`, `crates/lohuwika-core/` (check), CLI, `CHANGELOG.md`.

## Out of scope

- Derating curves over temperature, pin-pair limits (rest of LIB-03). Studio traffic light (V30b).

## Decisions and assumptions

- 2026-12-09: Instantaneous plus optional average power (assumed). Error range E1090–E1099.
