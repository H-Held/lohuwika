# 280 - `import asc`: nets like `vol_p` in `E` and `G` lines are taken for keywords; E0209 twice

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/280-asc-keyword-like-nets
- Merge into: dev
- Needs: none
- Related: 266, 229, 278
- Decision: none
- Version impact: Z

## Goal

`keyword()` in `asc/value.rs` reads the letters up to the first other character. The net `vol_p` counts as `VOL`,
`poly_in` as `POLY`. Only `E` and `G` lines written as directive text are affected.

| Text on the sheet | Netlist today | Expected |
|---|---|---|
| `!E2 a 0 vol_p 1p8 1k5` | `E2 a 0 vol_p 1.8p 1.5k` | `E2 a 0 vol_p 1p8 1.5k` |
| `!E1 a 0 poly_in 0 4k7` | `E1 a 0 poly_in 0 4k7` | `E1 a 0 poly_in 0 4.7k` |

Second small bug of the same review: a state machine with a variable named `state` prints E0209 two times.

## Requirements

- R1: Both lines give the expected text.
- R2: A net called exactly `cur`, `vol`, `table`, `freq` or `value` is a net when it stands where a net is expected, and the keyword forms still work.
- R3: E0209 for a variable named `state` is printed once.

## Edge cases and errors

- `VOL=`, `CUR=`, `TABLE`, `POLY(n)`, `VALUE=`, `FREQ`, also in lower case and with blanks: as before.

## Affected areas

- `crates/lohuwika-spice/src/asc/value.rs`, `crates/lohuwika-spice/src/parts/machine.rs`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 278; a cleanup does not fix bugs.
