# 216 - Summary

## Result

- Engine: device `Kind::Charge` (`Circuit::charge`). A charge `q(controls)` between two nodes;
  current `dq/dt`, integrated as charge (trapezoid, BE, BDF2). Earlier charges come from the
  accepted points, so a nonlinear `q` moves exactly `q(end) - q(start)`. AC: `jw dq/dv`.
  The compiled solver refuses it (`charge element`); the general transient solver runs it.
- Parts: element `type = "charge"` with `q`; `ddt(x)` in `expr` of B elements and outputs.
  The builder turns `ddt(x)` into a helper net: charge `x` from ground into the net, 1 Ohm back.
- Errors: `E0500 ddt() is only allowed in part expressions` (netlist, exit 1);
  `E0501 charge element <name>: missing q` (libcheck and `run --library`, exit 1, file
  unchanged); `ddt()` elsewhere in a part is E0082; `q` on another element is E0004.
- Example part `generic_capacitor_dc_bias` (R6): q = C v_half atan(v / v_half), with a test.
- Docs: library/SPEC.md 9.2, 9.3, 15.3 and changelog; docs/api/library.md; E0501 explain text.

## Decisions

- 2026-12-26: `ddt()` as helper charge plus 1 Ohm, not an own integrator in the expression
  tape. Reason: same charge integration for R2 and R3, Newton Jacobian for free.
- 2026-12-26: earlier charges are evaluated again from the accepted points, not stored. Reason:
  no state to keep in step with snapshots, operating point and shooting.
- 2026-12-26: `^` follows ngspice (`|x|^y`), so test parts write `v*v*v`.
- 2026-12-26: the E0501 and E0082 fixtures are in `crates/lohuwika-libcheck/tests/fixtures/charge`.
  Below `library/tests` the differential skip list would leave 137 of 513 cases out, above the
  quarter of `skip_list_is_valid`. Same way as TC-296-1.
- 2026-12-26: C3 puts 1e12 Ohm next to the linear C. The B element of the `ddt()` part has
  GMIN = 1e-12 S across it, up to 2e-12 A at 2 V, above the 1e-12 A limit of R4.
- 2026-12-26: the Miller test drives the gate with a current pulse from 1 us. With a constant
  current there is no operating point.

## Rejected

- `^3` in the cubic part: `|v|^3` gives a negative capacitance below 0 V and diverges.

## Tests

- `cargo test --workspace --release --locked --no-fail-fast -j 4` on 48a9e976 (dev merged):
  `passed 3563 failed 4 ignored 20`. The 4 are `lohuwika-layout --test field` browser tests:
  `no headless browser` on this machine (known, accepted; CI has Chrome).
- `cargo test --release -p lohuwika-cli --test charge`: `test result: ok. 13 passed; 0 failed`.
- `cargo test -p lohuwika-core --release --test golden`: `test result: ok. 3 passed; 0 failed`
  (`all_golden_cases_match_cpp_engine` ok, golden data unchanged).
- `lohuwika-libcheck check --deny-warnings library/`: `checked 63 files: 0 errors, 0 warnings`.
- clippy `-D warnings`, `cargo deny check`, `cargo fmt --check`: clean.
- Times (median of 3): `speed_medium::c5` 9.9 s, `speed_medium::c6` 15.4 s, others below 0.3 s.
- Measured by hand: cubic charge error 6.1e-16 C (limit 1e-12), the C(v) dV checker 3.5e-11 C;
  Miller plateau 45.596 us against Qgd/I = 45.506 us (0.2 %).

## Test changes

- TC-216-1: number of codes 79 to 80 (E0501).
- TC-216-2: `every_code_has_negative_test` also reads `lohuwika-libcheck/tests/fixtures/charge`.

## Open points

- No ngspice cross-check of the charge results; the references are analytic (q(v), Qgd/I).
- `--fixed-step` subdivides steps of nonlinear circuits (cubic: about 301k accepted points
  for 5000 steps). Existing behaviour, not changed here.
- 221 still needs 223.

## Version impact

Y. Last complete PROGRESS.md: commit 48a9e976.
