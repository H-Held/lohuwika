# 211 - Progress

Updated: 2026-12-22 00:45 UTC

## State

Started. Reading engine API (`Circuit`, `Settings`, probes, `meter`).

## Next step

Prototype probe helper and Tellegen/KCL checker on linear RLC.

## Decisions and assumptions

- 2026-12-22: branch currents via 0 V meters (`Circuit::meter`) at every device
  terminal, as rd.md "test support adds a probe". Sources and inductors use their
  own probe. Reason: currents from the solver, not re-derived from models.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
