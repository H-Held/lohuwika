# 081 - Progress

Updated: 2026-12-26 00:20 UTC

## State

Phase 1 (measure) started. Prototype benchmark as an example program in
`crates/lohuwika-core/examples/` (no engine change, see C4).

Benchmark `crates/lohuwika-core/examples/exact_steps.rs` works. First numbers (machine load
13 to 68, not final): lc7 -81 %, dense30 -84 % at the error of the engine default
(reltol 1e-4); rc_ladder_100 +83 %; buck and mixed30 not reached by the fixed-step prototype.
So R2 is met (2 circuits): phase 2 is built.

## Next step

Phase 2: `.options linexact=1`, module `sim/circuit/linexact.rs`, hook in `table::solve`.
Final benchmark numbers at low load for `docs/design/081-exact-steps.md`.

## Decisions and assumptions

- 2026-12-26: LoHuWiKa#080 (PRIMA) is not on `dev` (blocked). The "080-style reduced model" is
  replaced by a dense RC network (every node pair with R and C), the shape a reduced model has.

## Rejected approaches

- Reference of the diode circuits by prototype trapezoid at tstep/64 with Richardson: the
  diode-capacitor loops are stiff (time constant below 1 ns), trapezoid rings, Richardson
  correction 0.1 V. Replaced by a tight engine run.
- Reference jumps by `ExactStepper` with 32 squarings: squaring loses digits (`M` near `I`),
  error floor 5e-7. Fixed: sub-step near 1e-3 / rate, two maps (m, m+1) extrapolated.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
