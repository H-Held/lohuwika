# 150 - Part format: limit the state of a `tau` signal (anti-wind-up), use it in `generic_opamp`

- Status: in-progress
- Difficulty: hard (part format change, engine, SPEC and one part; risk of new convergence problems at the limit)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/150-signal-state-limit
- Merge into: dev
- Needs: none (010 done)
- Related: 010
- Decision: decisions/closed/2026-12-15-010-opamp-limit-before-pole.md (option B)
- Version impact: Y

## Goal

With option A, `generic_opamp` filters first and limits after. In saturation the
state of the `tau` signal runs far past the rails (up to `a_ol` times the input
difference). Recovery then takes up to about 100 ms at default values (`tau` 15.9 ms).
A real op-amp recovers in microseconds. A state limit on the filtered signal
fixes this: the low-pass state never leaves the given range.

## Requirements

- R1: `[[model.signals]]` with `tau` gets optional `min` and `max` (expressions). The
  low-pass state stays in `[min, max]`. Without them: behaviour unchanged.
- R2: `library/SPEC.md` describes the fields, units and the behaviour at the limit.
- R3: `generic_opamp` uses the state limit (rails minus `v_headroom`). Its description
  no longer says "wind-up" wrongly.
- R4: New `tran` reference test for `generic_opamp`: overdrive, then back to the linear
  range. Output follows within a few `tau / a_ol`-scale times, not `tau`.
- R5: The `tran` test of option A (gain 10, 1 kHz, 2 V peak to peak) still passes.

## Edge cases and errors

- `min` > `max`: load error with a code in `library/docs/errors/`.
- `min`/`max` without `tau`: load error (no state to limit).
- Limit expressions that depend on node voltages (supply rails): allowed, evaluated each step.
- `.op`: state equals the limited target; result as without the feature.

## Affected areas

- `library/SPEC.md`, `crates/lohuwika-libformat/src/part/behavior.rs`, engine signal stamp,
  `library/parts/generic_opamp.toml`, `library/docs/errors/`.

## Out of scope

- Slew-rate limit, other parts.

## Decisions and assumptions

- 2026-12-15: Henry chose A for 010 and wants B as its own ticket afterwards.
- Field names `min`/`max` assumed. Better names are fine if SPEC stays consistent.
