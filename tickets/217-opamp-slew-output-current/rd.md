# 217 - `generic_opamp`: slew-rate limit and output current limit

- Status: in-progress
- Difficulty: hard (macromodel change, interaction with state limit of 150)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/217-opamp-slew-isc
- Merge into: dev
- Needs: none
- Related: 150 (state limit in `generic_opamp`, same file), 212 (exact targets), 216
- Decision: none
- Version impact: Y

## Goal

`generic_opamp` has no slew-rate and no output current limit. Real parts (for
example LM2902B: 0.5 V/µs, short-circuit current ±40 to ±60 mA) cannot be
described. Source: gap list of the Lichtmodul v1.3 part library (Henry, 2026-12-21), item L3 (slew part), L11.

## Requirements

- R1: Two features in `library/parts/generic_opamp.toml`, both off by default:
  `slew_limit` with parameter `slew_rate` (V/s, default 0.5e6, min > 0) and
  `current_limit` with parameter `i_out_max` (A, default 40 mA, min > 0).
- R2: Large step in a buffer: output slope ≤ `slew_rate` (max over run, 1 %
  margin), and equal to `slew_rate` within 2 % on the linear part of the ramp.
- R3: Output into 0 Ω load: |I(out)| ≤ `i_out_max` (1 % margin), output
  voltage follows the load line.
- R4: With both features off: waveforms of all existing tests and examples
  unchanged (same bytes of the CSV).
- R5: Part description and `docs/api/library.md` updated ("Not modelled" list).

## Edge cases and errors

- `slew_rate <= 0` or `i_out_max <= 0`: existing parameter range error of
  libcheck with the parameter name, file unchanged.

## Affected areas

- `library/parts/generic_opamp.toml`, its reference tests, `docs/api/library.md`

## Out of scope

- Common-mode range check (177 `[[limits]]`). Input offset, noise.

## Decisions and assumptions

- 2026-12-21: defaults keep today's behaviour (R4) (assumed).
- 2026-12-21: features instead of "0 = unlimited": SPEC section 8 switches optional behaviour by feature (`esr`, `thermal`), and no part uses 0 as "off". Default values from the LM2902B range of the goal.
- 2026-12-21: C4: at most 13.5 V / `r_out` 50 Ohm = 0.27 A flows.
