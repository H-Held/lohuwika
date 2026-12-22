# 060 - FFT of transient results: spectrum, THD, SNR, SINAD, SFDR, ENOB

- Status: in-progress
- Difficulty: hard (windowing, coherent sampling, exact definitions of the figures)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/060-fft
- Merge into: dev
- Needs: none
- Related: 054 (`.meas` syntax; FFT figures become measures if 054 is merged first), 071
- Decision: none
- Version impact: Y

## Goal

Audio, ADC and power designers judge signals in the frequency domain.
Pure post-processing of the transient result, no engine change.

## Requirements

- R1: `.four`-style directive `.fft <signal> [from=<t>] [to=<t>] [n=<points>] [window=rect|hann|blackman] [fund=<f>]`.
  Default window `hann`, `n` next power of 2 ≥ samples in window (max 2^20).
  Result curve resampled to uniform grid by linear interpolation.
- R2: `--fft-out <file>`: CSV `freq_hz,magnitude_db,phase_deg` per `.fft`.
- R3: Figures per `.fft` on stderr: fundamental frequency and amplitude,
  THD (harmonics 2–10, %), SNR, SINAD, SFDR (dB), ENOB = (SINAD − 1.76) / 6.02.
- R4: If 054 is on `dev`: `.meas tran <name> thd|snr|sinad|sfdr|enob <signal> ...` usable with `.check`.
- R5: Docs `docs/api/fft.md`: definitions with formulas and source.

## Edge cases and errors

- Fewer than 64 samples in window: `error E1030: .fft <signal>: only <n> samples in window, need 64`, exit 1.
- `fund` not given and no clear peak (largest bin < 10 dB above median): `error E1031: .fft <signal>: no fundamental found; set fund=<f>`, exit 1.
- Fundamental harmonic above Nyquist: harmonic left out, line `notice: harmonic <k> above Nyquist, not counted`.
- `--fft-out` without `.fft`: `error E1032: --fft-out needs a .fft directive`, exit 2.

## Affected areas

- `crates/lohuwika-math/` (FFT, windows), directive parsing, CLI output, `docs/api/fft.md`, `CHANGELOG.md`.

## Out of scope

- AC analysis (065). Studio plot (later).

## Decisions and assumptions

- 2026-12-09: Own radix-2 FFT in `lohuwika-math` or crate `rustfft` (MIT/Apache) — builder decides, `THIRD_PARTY.md` entry if crate (assumed).
