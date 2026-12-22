# 150 - Progress

Updated: 2026-12-22 21:00 UTC

## State

All requirements done. Waits for the merge queue (after LoHuWiKa#064, whose branch is merged here).

## Next step

Merge `dev`, full run, `SUMMARY.md`, merge.

## Decisions and assumptions

- 2026-12-22: the state gets a node of its own and is held at the limits by 1e6 S; the signal is the
  clamped state. So the signal is never outside the limits, and the state passes them by at most
  `(expr - limit) * 1e-6`.
- 2026-12-22: no new error codes. E0003 (old format version), E0004 (without `tau`), E0034 (constant
  `min` above `max`), E0211 (parameters of an instance cross) fit.
- 2026-12-22: limits that cross while running count as their middle. A supply that starts at 0 V must
  not stop the run.
- 2026-12-22: `min` and `max` belong to format 0.2, which is not released yet. `generic_opamp` moves to
  format 0.2 and version 0.3.0.
- 2026-12-22: the format errors are tested in `signal_state_limit.rs`, not as fixtures. The old C++
  program does not know the keys, and `skip_list_is_valid` allows at most a quarter of the comparison to
  be left out. That limit stays.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test signal_state_limit` (C1 to C6) | `10 passed; 0 failed` |
| C2: CSV of a part without the keys, base and branch | same SHA-256 |
| `lohuwika library-test library` | `43 passed, 0 failed, 8 parts skipped, 0 parts without test` |
| fast tests of libformat, libcheck, spice, cli | the two tests below failed as expected, rest passed |

## Test changes

- TC-150-1: `recovery_from_saturation_at_the_slew_rate`: fast recovery without `slew_limit` too.
- TC-150-2: `opamp_gain_test_detects_a_limit_before_the_pole`: the new reference test finds the fault too.

## Open problems

None.
