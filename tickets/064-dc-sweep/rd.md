# 064 - DC sweep `.dc`

- Status: in-progress
- Difficulty: hard (continuation from point to point, nested sweep, hysteresis circuits)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/064-dc-sweep
- Merge into: dev
- Needs: none
- Related: 061 (OP solver; merge early, same code), 054 (`.meas dc`)
- Decision: none
- Version impact: Y

## Goal

Transfer curves and I-V curves: sweep a source, solve DC per point.

## Requirements

- R1: `.dc <source> <start> <stop> <incr> [<source2> <start2> <stop2> <incr2>]`.
  Source = independent V or I source, or `temp`, or `param <name>`.
- R2: CSV: first column the swept value (second sweep: two columns), then all
  node voltages and source currents.
- R3: Each point starts from the previous solution.
- R4: With 054: `.meas dc <name> max|min|find|when ...` over the sweep axis.

## Edge cases and errors

- Point does not converge: `error E1041: .dc point <value> did not converge`, exit 1, CSV up to last good point.
- More than 1 000 000 points: `error E1042: .dc gives <n> points, limit 1000000`, exit 1.
- Unknown source: `error E1043: .dc: unknown source '<s>'`, exit 1.

## Affected areas

- Directive parsing, `crates/lohuwika-core/` (DC loop), CLI, docs, `CHANGELOG.md`.

## Out of scope

- `.tf` transfer function analysis (later).

## Decisions and assumptions

- 2026-12-09: Errors share E1040 range with 061 (assumed).
- 2026-12-21: `.dc temp` changes results only with temperature effects (LoHuWiKa#218); C13 runs only then (assumed). LoHuWiKa#054 is archived, so C5 and C11 always run.
