# 245 - Progress

Updated: 2026-12-30 18:10 UTC

## State

Done: limit with rounding term, both tests run, flipped currents found in three circuits. Waits for the batch run.

## Next step

Batch with 331, 332, full run, CI, merge.

## Decisions and assumptions

- 2026-12-30, Henry: A, `G · v` of the whole circuit.
- 2026-12-30: G comes from R and C only. Diodes, transistors and switches are left out: the limit is tighter and all six
  circuits still pass (largest error 0.695 of the limit, `diode_bridge` at ground).
- 2026-12-30: trapezoid uses 2 C / h in every step, also in the few backward Euler steps.

## Tests

| Command | Result |
|---|---|
| `cargo test --release --locked -p lohuwika-core --test invariants --test mms` | 24 and 3 passed, 0 ignored |

Flipped currents above 1 nA not found: `rlc` 0 of 9490, `diode_bridge` 0 of 10076, `mos_switch` 0 of 14572, `ideal_switch` 4 of
2930, `transformer` 0 of 5844, `opamp` 0 of 6047. The 4 are `r1` and `s1` (2.4 nA) in the 1e-14 s step.

## Test changes

TC-245-1, see `docs/TEST_CHANGES.md`.
