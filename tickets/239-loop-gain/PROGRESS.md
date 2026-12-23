# 239 - Progress

Updated: 2026-12-23 08:10 UTC

## State

Done. `.loop <probe>` next to `.ac`, margins, docs and tests.

## Next step

Full test run and merge.

## Decisions and assumptions

- 2026-12-23: the frequencies come from the `.ac` line. R3 gives `.loop` only the probe.
- 2026-12-23: the probe is a voltage source, the signal runs from its first to its second node. The formula of
  Middlebrook needs a direction. A wrong one gives a notice.
- 2026-12-23: formula of Middlebrook without quotients, so an input without current (`Ti` infinite) works.
- 2026-12-23: the frequency of a crossing is solved exactly, not interpolated. So the margins do not depend on the points.
- 2026-12-23: phase margin = 180 - |phase|, continuous phase. Several crossings: the smallest value, and the number.
  Gain margin: the one closest to 0 dB.
- 2026-12-23: unknown probe is E1000, the code of an unknown signal in `.meas` and `.fft`. No new code.
- 2026-12-23: `--save`, `.meas` and `.check` are refused with `.loop`; `.save` and `.probe` give a notice.

## Rejected approaches

- Method of Tian: independent of the direction, but the ticket asks for Middlebrook. Limit documented.
- Own frequency words on the `.loop` line: a second form without a need.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core -p lohuwika-cli`, fast tests | 1952 passed; 0 failed; 6 ignored |
| `cargo test --release -p lohuwika-spice`, fast tests | 290 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test loop_gain` | 13 passed; 0 failed |
| 114 netlists with `.ac` or `.tran` (of the repository, and 4 larger `.ac` circuits), build before and after | 114 compared, 0 different (output and exit code); 52 of them run to the end, the others stop with the same exit code |
| clippy, whole workspace; `cargo fmt --check` | clean |

## Test changes

None.

## Open problems

- No comparison with ngspice or LTspice: not available here.
