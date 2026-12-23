# 239 - Summary

- Result: `.loop <probe>` next to `.ac` prints the loop gain at a voltage source inside the loop (double injection of
  Middlebrook, the loop stays closed), phase margin and gain margin on standard error. Docs:
  [loop-gain.md](../../../docs/api/loop-gain.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/239-loop-gain/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the frequencies come from the `.ac` line | R3 gives `.loop` only the probe |
| 2026-12-23 | the probe is a voltage source, the signal runs from its first to its second node; a wrong direction gives a notice | the formula of Middlebrook needs a direction |
| 2026-12-23 | formula without quotients | an input without current, for example a gate, has an infinite `Ti` |
| 2026-12-23 | crossings are solved exactly, not interpolated | margins do not depend on the number of points |
| 2026-12-23 | phase margin is 180 degrees minus the magnitude of the continuous phase; of several crossings the smallest value, for the gain margin the one closest to 0 dB, with their number | a delay may turn the phase more than once |
| 2026-12-23 | unknown probe is E1000, no new code | existing error for an unknown signal |
| 2026-12-23 | `--save`, `.meas`, `.check` are refused with `.loop`; `.save`, `.probe` and `ac` values have no effect | the table has only the loop gain |

## Rejected approaches

- Method of Tian: needs no direction, but the ticket asks for Middlebrook. The difference is in the docs.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core -p lohuwika-cli`, fast tests | 1952 passed; 0 failed; 6 ignored |
| `cargo test --release -p lohuwika-spice`, fast tests | 290 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test loop_gain` | 13 passed; 0 failed |
| 114 netlists with `.ac` or `.tran` (of the repository, and 4 larger `.ac` circuits), build before and after | 114 compared, 0 different (output and exit code); 52 of them run to the end, the others stop with the same exit code |
| clippy, whole workspace; `cargo fmt --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3348 passed 0 failed 17 ignored (batch of 239 066 301 302 017) |

## Test changes

None.

## Not verified, open points

- No comparison with ngspice or LTspice (not available here). References are formulas: integrator with a pole, three
  poles, loaded probe at two places, delay, double integrator, double high-pass.
- No real switching converter was checked. Such a loop needs an averaged model.
- Voltages count against node 0: a loop with a floating return path gives a wrong value (documented).
- `Circuit::small_signal` users: `System` in `ac.rs` (matrix with its factors) is new and the same text as in 066.
