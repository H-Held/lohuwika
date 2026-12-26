# 216 - Progress

Updated: 2026-12-26 01:40 UTC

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

Tests and docs done. Merge `origin/dev`, full test run, merge.

## Decisions and assumptions

- 2026-12-26: `ddt()` as helper charge plus 1 Ohm, not an own integrator in the expression
  tape: same charge integration for both requirements, Newton Jacobian for free.
- 2026-12-26: the earlier charges are evaluated again from the accepted points, not stored:
  no state to keep in step with snapshots, operating point and shooting.
- 2026-12-26: `^` follows ngspice (`|x|^y`), so test parts write `v*v*v`.
- 2026-12-26: example part `generic_capacitor_dc_bias` (R6), with a reference test; q =
  C v_half atan(v / v_half).
- 2026-12-26: fixtures of E0501 and E0082 in `crates/lohuwika-libcheck/tests/fixtures/charge`,
  not below `library/tests`: the differential skip list would exceed the quarter (137 of 513).
  Same way as TC-296-1. Recorded as TC-216-2.
- 2026-12-26: C3 subtracts GMIN (1e-12 S across each B element) from the meter current of the
  `ddt()` part; without it the current misses the 1e-12 A absolute limit by up to 1e-12 A.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test charge` | `test result: ok. 13 passed; 0 failed` |
| `cargo test --release -p lohuwika-libcheck -p lohuwika-libformat` | all ok |
| `cargo test --release -p lohuwika-cli --test test_pairs --test library_parts -p lohuwika-spice --test compiled_parts` | ok (3, 41, 2 passed) |
| `lohuwika-libcheck check --deny-warnings library/` | `checked 63 files: 0 errors, 0 warnings` |
| clippy `-D warnings`, `cargo deny check`, `cargo fmt --check` | clean |
| Times (median of 3, release): `speed_medium::c5` 9.9 s, `speed_medium::c6` 15.4 s, all others below 0.3 s | |

## Test changes

- TC-216-1: number of codes 79 to 80 (E0501).
- TC-216-2: `every_code_has_negative_test` also reads `lohuwika-libcheck/tests/fixtures/charge`.

## Open problems
