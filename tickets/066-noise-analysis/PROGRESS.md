# 066 - Progress

Updated: 2026-12-23 09:00 UTC

## State

Done. `.noise`, `--noise-detail`, `.temp`, `kf` and `af`, docs and tests.

## Next step

Full test run and merge.

## Decisions and assumptions

- 2026-12-23: one solve with the transposed matrix per frequency for all sources, one normal solve for the gain. The gain
  of the normal solve shows when two halves of a bridge cancel; then it counts as 0.
- 2026-12-23: channel noise of the MOSFET with gd0 and the factor of van der Ziel, not 8/3 k T gm: right also in the
  linear region. In saturation both are the same.
- 2026-12-23: flicker noise `kf |Id|^af / f`. The models have no oxide thickness, so no division by Cox L².
- 2026-12-23: `.temp` works only with `.noise` and changes only the thermal noise. Without `.noise` the error stays.
- 2026-12-23: integral with a power law between two points: exact for white and 1/f noise.
- 2026-12-23: noise of an `Admittance` is 4 k T Re(Y).
- 2026-12-23: names in messages are lower case (`'r1'`, the eval has `'R1'`), as in all messages of the import.
- 2026-12-23: library op-amps and noise parts have no noise here; two notices say so.

## Rejected approaches

- One solve per noise source: as many solves as elements.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core -p lohuwika-spice -p lohuwika-cli`, fast tests | 2251 passed; 0 failed; 6 ignored |
| `cargo test --release -p lohuwika-cli --test noise_analysis` | 17 passed; 0 failed |
| 114 netlists with `.ac` or `.tran` (of the repository, and 4 larger `.ac` circuits), build before and after | 114 compared, 0 different (output and exit code); about half of them stop with an error in both builds |
| clippy, whole workspace; `cargo fmt --check` | clean |

## Test changes

None.

## Open problems

- No comparison with ngspice: not available here.
