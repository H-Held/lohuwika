# 060 - Summary

- Result: `.fft <signal>` prints THD, SNR, SINAD, SFDR and ENOB of a transient result; the same
  figures as `.meas tran <name> thd` and so on, usable with `.check`. `run --fft-out <file>` writes
  the spectrum. Docs: [docs/api/fft.md](../../../docs/api/fft.md)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `79d8c14`, `tickets/060-fft-analysis/PROGRESS.md`

## Decisions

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
| `cargo test --release -p lohuwika-cli --test fft` (C1 to C12) | `13 passed; 0 failed` |
| `lohuwika-math`, `lohuwika-spice` | all pass |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 1969 passed 0 failed 16 ignored |

Measured: 1 % second harmonic gives THD 0.99999 %; 8 bit steps give ENOB 8.0 within 0.3.

## Test changes

None: only new tests.

## Not verified, open points

- No comparison with another simulator. References are signals with known lines and the sum of the
  definition of the transform.
- `.fft` takes a signal, not an expression `{...}`.
