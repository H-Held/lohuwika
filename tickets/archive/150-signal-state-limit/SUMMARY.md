# 150 - Summary

- Result: signals with `tau` take `min` and `max`, limits of the low-pass state (part format 0.2).
  `generic_opamp` 0.3.0 uses them: after 10 ms of tenfold overdrive the output is linear again within
  100 us, before it stayed saturated for more than 3 ms.
  Docs: [library/SPEC.md](../../../library/SPEC.md#94-signals-modelsignals)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `5ed42fe`, `tickets/150-signal-state-limit/PROGRESS.md`

## Decisions

- 2026-12-22: the state has a node of its own and is held at the limits by 1e6 S; the signal is the
  clamped state. So the signal is never outside the limits.
- 2026-12-22: no new error codes: E0003 (old format version), E0004 (without `tau`), E0034 (constant
  `min` above `max`), E0211 (parameters of an instance cross).
- 2026-12-22: limits that cross while running count as their middle, because a supply starts at 0 V.
- 2026-12-22: the format errors are tested in `signal_state_limit.rs`, not as fixtures. The old C++
  program does not know the keys, and `skip_list_is_valid` allows at most a quarter of the comparison
  to be left out. That limit stays.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test signal_state_limit` (C1 to C6) | `10 passed; 0 failed` |
| C2: CSV of a part without the keys, base and branch | same SHA-256 |
| `lohuwika library-test library` | `43 passed, 0 failed, 8 parts skipped, 0 parts without test` |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2217 passed 0 failed 16 ignored (batch of 085 219 064 150 011) |

## Test changes

- TC-150-1: `recovery_from_saturation_at_the_slew_rate`: the output recovers fast without `slew_limit`
  too.
- TC-150-2: `opamp_gain_test_detects_a_limit_before_the_pole`: the new reference test finds the
  planted fault too.

## Open points

- The next new fixtures below `library/tests` that the old C++ program does not know reach the limit
  of `skip_list_is_valid` (a quarter). Then the comparison needs a decision.
