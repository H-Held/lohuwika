# 060 - FFT of transient results - Eval

## Setup

`cargo build --release --locked`. Sources: `sin(0 1 1k)` with added 2nd harmonic 1 % (`B` source).

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | positive | 1 kHz sine + 1 % 2nd harmonic, 10 periods, `window=hann` | fundamental 1000 Hz ±0.5 %, THD 1.00 % ±0.05 |
| C2 | R3 | positive | pure sine, coherent window, `window=rect` | THD < 0.01 %, SFDR > 80 dB |
| C3 | R3 | positive | sine quantised to 8 bit by `B` source | ENOB 8.0 ±0.3 |
| C4 | R2 | positive | `--fft-out f.csv` | peak row at 1000 Hz, header `freq_hz,magnitude_db,phase_deg` |
| C5 | R1 | negative | window with 30 samples | exit 1, `error E1030: .fft v(out): only 30 samples in window, need 64` |
| C6 | R3 | negative | DC + white noise, no `fund` | exit 1, `E1031` |
| C7 | - | negative | fundamental 400 kHz, sample rate 1 MHz | notice lines for harmonics ≥ 2, exit 0 |
| C8 | R4 | positive | (if 054 merged) `.meas tran t thd v(out)` + `.check t max=2` | PASS, exit 0 |
| C9 | R4 | negative | (if 054 merged) `.check t max=0.5` | FAIL, exit 3 |
| C10 | R2 | negative | `--fft-out f.csv` without `.fft` | exit 2, `error E1032: --fft-out needs a .fft directive` |
| C11 | R5 | positive | link check `docs/api/fft.md` | all links valid |
| C12 | R5 | negative | temp copy of `docs/api/fft.md` with one broken link, link check | check fails and names the link |

## Required tests

- `all`

## Done when

- All checks pass, `docs/api/fft.md` exists.
