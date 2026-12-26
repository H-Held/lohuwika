# 216 - Progress

Updated: 2026-12-26 00:30 UTC

## State

- Core: device `Kind::Charge` (`Circuit::charge`): charge `q(controls)` between two nodes,
  current `dq/dt` in `cap_current`, companion of the charge (trapezoid, BE, BDF2); earlier
  charges from the accepted points. AC: `jw dq/dv_k`. Compiled solver: refused
  (`charge element`), interpreted transient runs it.
- Parts: element `type = "charge"` with `q`; `ddt(x)` in `expr` of B elements and outputs. The
  builder turns `ddt(x)` into a helper net: charge `x` from ground into the net, 1 Ohm back.
- Netlist: `ddt()` is `E0500 ddt() is only allowed in part expressions`.
- libcheck: E0501 `charge element <name>: missing q`; `ddt()` elsewhere is E0082.

## Next step

Tests `crates/lohuwika-cli/tests/charge.rs`, docs, full test run.

## Decisions and assumptions

- 2026-12-26: `ddt()` as helper charge plus 1 Ohm, not an own integrator in the expression
  tape: same charge integration for both requirements, Newton Jacobian for free.
- 2026-12-26: the earlier charges are evaluated again from the accepted points, not stored:
  no state to keep in step with snapshots, operating point and shooting.
- 2026-12-26: `^` follows ngspice (`|x|^y`), so test parts write `v*v*v`.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
