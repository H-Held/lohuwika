# 081 - Progress

Updated: 2026-12-26 00:20 UTC

## State

Phase 1 (measure) started. Prototype benchmark as an example program in
`crates/lohuwika-core/examples/` (no engine change, see C4).

## Next step

Write the benchmark: 5 circuits, engine runs (settings of `lohuwika run`) against the
`ExactStepper` prototype at equal max error.

## Decisions and assumptions

- 2026-12-26: LoHuWiKa#080 (PRIMA) is not on `dev` (blocked). The "080-style reduced model" is
  replaced by a dense RC network (every node pair with R and C), the shape a reduced model has.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
