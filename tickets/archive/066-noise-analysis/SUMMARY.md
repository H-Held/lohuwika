# 066 - Summary

- Result: `.noise v(<out>[,<ref>]) <source> dec|oct|lin <points> <fstart> <fstop>` prints the noise density at the output
  and at the input, `--noise-detail` the contribution of every element, and the noise over the range goes to standard
  error. Thermal, shot, channel and flicker noise. Docs: [noise-analysis.md](../../../docs/api/noise-analysis.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/066-noise-analysis/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | one solve with the transposed matrix per frequency, `ComplexLu::solve_transposed` | one solve for all noise sources |
| 2026-12-23 | channel noise of the MOSFET is 4 k T γ gd0 (van der Ziel) | right in the linear region too; in saturation it is 8/3 k T gm |
| 2026-12-23 | flicker noise is `kf \|Id\|^af / f`, `kf` and `af` only for MOSFETs | the models have no oxide thickness, so no division by Cox L²; a `kf` of a SPICE level 1 model must be converted (documented) |
| 2026-12-23 | `.temp` works only with `.noise` and changes only the thermal noise, with a notice; else the old error stays | the models do not depend on the temperature |
| 2026-12-23 | integral with a power law between two points | exact for white and 1/f noise |
| 2026-12-23 | the name in E1170 is lower case, `'r1'` instead of `'R1'` of the eval | all messages of the import are |
| 2026-12-23 | expressions have no noise, noise parts are silent, two notices say so | R2 names only R, D, Q, M |
| 2026-12-23 | not together with `.meas`, `.fft`, `--save`, `--format bin`, `--thin` | no meaning or no format yet |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-core -p lohuwika-spice -p lohuwika-cli`, fast tests | 2251 passed; 0 failed; 6 ignored |
| `cargo test --release -p lohuwika-cli --test noise_analysis` | 17 passed; 0 failed |
| 114 netlists with `.ac` or `.tran` (of the repository, and 4 larger `.ac` circuits), build before and after | 114 compared, 0 different (output and exit code); about half of them stop with an error in both builds |
| clippy, whole workspace; `cargo fmt --check` | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 3348 passed 0 failed 17 ignored (batch of 239 066 301 302 017) |

## Test changes

None.

## Not verified, open points

- No comparison with ngspice (not available here). References are formulas and small-signal circuits solved in the tests.
- C6 (no gain at one frequency) uses a test model, a real circuit never reaches exactly 0. Two circuits without a gain at
  any frequency are tested through the CLI.
- The op-amps of the library have no input noise. The noise parts of the library (LoHuWiKa#230) are not counted. Both
  need their own ticket.
- `kf` of diodes and BJTs is still an error.
- 10 points per decade give the noise of an RC low-pass 0.1 % too low (documented).
- No time was measured.
