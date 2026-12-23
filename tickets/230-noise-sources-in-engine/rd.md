# 230 - Noise sources in the engine

- Status: in-progress
- Difficulty: hard (seeded series, same bits on every system, spectrum of pink noise)
- Task: LIB-02
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/230-noise-sources-in-engine
- Merge into: dev
- Needs: none (010 done)
- Related: 011, 012 (random stimulus: same generator)
- Decision: none
- Version impact: Y

## Goal

Parts of kind `noise_source` run and pass their reference tests. Independent
of loads and state machines.

## Requirements

Split from 011 on 2026-12-21. Numbers of requirements and checks as in 011.

- R5: Noise sources: time series generated before the run from `seed` (integer
  in `[model.noise]`) and parameters, applied as independent source with breakpoints. Same seed gives
  the same series bit for bit; different seed gives a different series.

## Edge cases and errors

- E0232 `noise source '<n>': seed required` (noise type `white`, `pink` or `burst` without `seed` in `[model.noise]`).
- No silent skip: the `SKIP` lines for `noise_source` parts are gone.

## Affected areas

- `crates/lohuwika-core/src/`: module noise. `docs/` explain text E0232, `CHANGELOG.md`, `docs/TASKS.md` row LIB-02.

## Out of scope

- Noise analysis `.noise` (066). Loads (011), state machines (229).

## Decisions and assumptions

- 2026-12-21: split from 011 (Henry: his AI decides which tickets to split).
- 2026-12-21: `seed` is a literal integer in `[model.noise]` (no instance parameter; `generic_noise_ripple` is periodic and has none). Seed tests use test parts (assumed).
