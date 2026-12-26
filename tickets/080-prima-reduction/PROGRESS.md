# 080 - Progress

Updated: 2026-12-26 07:10 UTC

## State

Locked, branch created. Design done, code starts.

## Next step

`crates/lohuwika-layout/src/peec/prima.rs`: network with ports, block Arnoldi, congruence,
subcircuit, report. Then tests.

## Decisions and assumptions

- 2026-12-26: No capacitance. `hf` (049) builds R and partial L only; a capacitance model
  (potential coefficients, dielectric) is a model of its own and 047 works in `peec/` too. The
  MNA form keeps a node capacitance block, so C can be added later without a change of the
  reduction.
- 2026-12-26: Ports are `<plus>:<minus>` pairs of terminals (pad `REF.PAD` or the name of a
  `[[dc_source]]`/`[[dc_sink]]`). RL copper has no ground, so every port needs its own minus.
- 2026-12-26: Code in the new file `peec/prima.rs` (child module, sees the private items of
  `peec`); `peec/mod.rs` gets one line, to keep the overlap with 047 small.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet. Expected: the tool lists of `unknown_tool_is_an_error` and `kelvin_through_the_cli`
get `peec` (as TC-049-1, TC-049-2).

## Open problems
