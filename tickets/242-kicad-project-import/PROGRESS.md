# 242 - Progress

Updated: 2026-12-25 23:50 UTC

## State

Locked. Design done, code not started. KiCad 10 (Arch package 10.0.9) is unpacked into a
private folder to make the reference netlists of C2 with `kicad-cli sch export netlist`.

## Next step

Move the S-expression reader into crate `lohuwika-sexpr`. Then module `kicad/` in
`lohuwika-spice`, then `lohuwika import kicad`.

## Decisions and assumptions

- 2026-12-25: shared place of the S-expression reader is a new crate `lohuwika-sexpr`
  without dependencies. `lohuwika-layout` re-exports it as `sexpr`, so its users stay
  unchanged. Reason: `lohuwika-spice` must not depend on `lohuwika-layout`.

## Ideas

## Rejected approaches

- `lohuwika-spice` depends on `lohuwika-layout`: pulls board analysis into the netlist
  crate.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
