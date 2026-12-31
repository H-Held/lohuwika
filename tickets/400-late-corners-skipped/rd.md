# 400 - Corners of sources late in a long run are skipped

- Status: in-progress
- Difficulty: medium (small change, but golden files must stay)
- Task: none
- Requested by: Henry (standing order, WORKFLOW.md "Cleanup ticket": bugs get their own ticket)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/400-late-corners-skipped
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#393, #399
- Decision: none
- Version impact: Z

## Goal

A short edge or pulse is not lost, however late it comes. Today `Waveform::next_event` passes over corners that are closer together than
its tolerance: `1e-12 * t` for PWL (3.6 ns after an hour), `1e-13 * t` for PULSE. A double still resolves about 5e-13 s after an hour.

Measured with `lohuwika run`, without a warning, exit 0:

- `V1 a 0 PWL(0 0 3600 0 3600.000000001 1 3600.000000002 1 3600.000000003 0)`, `R1 a 0 1k`, `.tran 1 3700`: the pulse is lost, v(a) is 0
  all the time. The same pulse at 36 s is there (0.99999 V).
- `V1 a 0 PWL(0 0 3600 0 3600.000000001 1)`, `R1 a b 1k`, `C1 b 0 10m`, `.options linexact=1`, `.tran 10 3640`: v(b) at the end is 0.98684 V,
  with `linexact=0` 0.98171 V, exact 0.98168 V.

## Requirements

- R1: Corners that a double can tell apart at their time are all named, for PULSE, PWL and the interference sources.
- R2: A corner that was just reached is not named again, also with the rounding of the sum of the steps.
- R3: With `linexact=1` a corner that lies inside a step does not change the slope of the whole step.
- R4: Runs without such corners keep their bytes (golden files, suite50).

## Edge cases and errors

- Corners at the same time count once.
- Corners closer than a double can tell apart: the run goes on, no endless loop.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/waveform.rs`, `interference.rs`, `linexact.rs`, `transient.rs` and `compiled/run.rs` (same tolerance),
  `docs/api/transient.md` (the exception named there goes away).

## Out of scope

- The step control between corners.

## Decisions and assumptions

- 2026-12-31: found by cleanup 399, both runs above repeated on `6d909644`. The fault is older than #393.
- 2026-12-31: proposal: a few units in the last place of `t` instead of `1e-12 * t`; one helper for the three copies (assumed).
- 2026-12-31: if golden files change after all, Henry decides (docs/TESTING.md).
