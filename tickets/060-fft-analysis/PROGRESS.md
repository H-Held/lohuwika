# 060 - Progress

Updated: 2026-12-22 UTC

## State

- Done: transform in `lohuwika-math`, spectrum and figures in `lohuwika-spice`
  (`measure/fft.rs`), `.fft`, `.meas tran <name> thd|snr|sinad|sfdr|enob`, `--fft-out`, docs.
- Checks C1 to C12 pass (`crates/lohuwika-cli/tests/fft.rs`).

## Next step

After 003: rows in `docs/TEST_PAIRS.md` for `.fft`, `--fft-out`, E1005, E1030, E1031, E1032. Then
merge `dev`, full run, merge.

## Decisions and assumptions

- 2026-12-22: own radix-2 transform, no crate `rustfft`: 50 lines, same bits on every system
  (`lohuwika-math`), no new dependency.
- 2026-12-22: E1031 also when the largest bin is no larger than white noise would give in 999 of
  1000 cases (4096 points: 13.2 dB instead of 10 dB). With 10 dB alone, noise with many points
  passes for a signal: its largest bin grows with the logarithm of their number.
- 2026-12-22: a line is its main lobe and its falling skirt. With the main lobe alone a clean sine
  between two bins would show a SINAD of about 30 dB.
- 2026-12-22: the weighted mean is taken off before the transform, or 0 Hz would cover the lowest
  bins.
- 2026-12-22: wrong options are E1002, unknown signals E1000, as for `.meas`; new E1005 for `fund`
  outside the spectrum.
- 2026-12-22: `.fft` with `.step`, `--mc`, `--wc`: notice, use `.meas`. With `--record none`:
  E1073, as `duty`.
- 2026-12-22: several `.fft` lines: `<file>`, `<stem>-2.<ext>` and so on.
- 2026-12-22: no harmonic below the Nyquist frequency: THD `-`, not 0.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test fft` | `13 passed; 0 failed` |
| `cargo test --release -p lohuwika-spice` | all pass (6 new unit tests) |
| `measure`, `record_none`, `cache`, `cli`, `step`, `tolerance`, `docs_commands` | all pass |
| `cargo clippy -p lohuwika-math -p lohuwika-spice -p lohuwika-cli --all-targets` | clean |

## Test changes

None: only new tests.

## Open problems

None.
