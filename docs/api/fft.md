# Spectrum of a signal (`.fft`)

LoHuWiKa#060. Spectrum of a transient result with the figures that audio, converter and power
designers use: THD, SNR, SINAD, SFDR, ENOB.

```spice
* 1 kHz with 1 % second harmonic
V1 a 0 SIN(0 1 1k)
B1 out 0 V={v(a)+0.01*sin(2*3.14159265358979*2000*time)}
R1 out 0 1k
.tran 1u 10m 0 1u
.fft v(out)
.meas tran distortion thd v(out)
.check distortion max=2
.end
```

```text
$ lohuwika run sine.cir -o sine.csv --fft-out spectrum.csv
name       | value   | unit | min | max | result
distortion | 0.99999 | %    | -   | 2   | PASS
signal | fund_hz | amplitude | unit | thd_%   | snr_db  | sinad_db | sfdr_db | enob_bit
v(out) | 1000    | 0.999997  | V    | 0.99999 | 116.639 | 40.0001  | 40.0001 | 6.35217
```

## `.fft`

`.fft <signal> [from=<t>] [to=<t>] [n=<points>] [window=rect|hann|blackman] [fund=<f>]`

| Option | Meaning | Default |
|---|---|---|
| `<signal>` | `v(<net>)`, `v(<a>,<b>)` or `i(<element>)`, as in [`.meas`](measurements.md) | |
| `from`, `to` | window, inside the `.tran` range | the whole range |
| `n` | points of the uniform grid, a power of 2 from 64 to 1048576 | next power of 2 from the number of samples in the window, at most 1048576 |
| `window` | window function | `hann` |
| `fund` | frequency of the fundamental in Hz | the largest line |

Several `.fft` lines are allowed. After the run, on standard error, after the table of the
measurements: one table with a row per line. `-`: no value.

`.meas tran <name> thd|snr|sinad|sfdr|enob <signal> [options as above]` gives one figure as a
measurement, for `.check`, `.step`, `--mc` and `--wc`. `.fft` itself is not evaluated with these
three (notice). Neither works with `--record none` (E1073).

`--fft-out <file>`: the spectrum as CSV with the header `freq_hz,magnitude_db,phase_deg`, from
0 Hz to half the sample rate. The first `.fft` goes to `<file>`, the second to `<stem>-2.<ext>`
and so on.

- `magnitude_db`: amplitude (peak, not RMS) in dB of 1 V or 1 A. At least -400.
- `phase_deg`: phase of the cosine at the start of the window. A sine that starts there has -90.

## Choose the window well

- **Settled part only:** start `from` after the start-up of the circuit.
- **Whole number of periods** if possible (`from=2m to=12m` for 1 kHz). Then `window=rect`
  is exact too.
- Otherwise `hann` (default). `rect` spreads a line over the whole spectrum then, and SNR and
  SINAD become useless.
- **Enough periods**, so that the lines of neighbouring harmonics do not overlap: at least 3 for
  `rect`, 5 for `hann`, 7 for `blackman`.
- **Small steps:** the samples are joined by straight lines. With the step `h` and the frequency
  `f` that adds errors of about `(2 pi f h)^2 / 8`: at 1 kHz and 1 µs 5e-6 of the amplitude. Set
  the maximum step in [`.tran`](transient.md).
- Parts of the signal above half the sample rate `n / (2 (to - from))` appear at wrong
  frequencies, as in a real converter. A larger `n` moves the limit up.

## Definitions

`T = to - from`, `x[k]` the linear interpolation of the signal at `from + k T / n`, `w[k]` the
window function, `m = sum(w x) / sum(w)` the weighted mean.

- **Spectrum:** `X[b] = sum over k of w[k] (x[k] - m) exp(-2 pi j b k / n)`, frequency `b / T`.
  Computed with the fast Fourier transform [1]. Amplitude `2 |X[b]| / sum(w)`; row 0 Hz of the
  CSV is `m`.
- **Windows** [2], with `u = 2 pi k / n`: `rect` 1; `hann` `0.5 - 0.5 cos(u)`; `blackman`
  `0.42 - 0.5 cos(u) + 0.08 cos(2u)`.
- **Power of a line:** sum of `|X[b]|²` over its largest bin and the main lobe around it (1 bin on
  each side for `rect`, 2 for `hann`, 3 for `blackman`), then on while the power still falls, up
  to half of the distance to the next harmonic. So a line between two bins counts fully.
  Amplitude from the power `P`: `2 sqrt(P / (n sum(w²)))`.
- **Fundamental** `P1`: the line at `fund`, or the largest one. Its frequency is then the centre
  of its power. Without `fund` it must be at least 10 dB above the median of all bins, and larger
  than the largest of as many bins of white noise would be in 999 of 1000 cases (4096 points:
  13.2 dB); otherwise E1031.
- **Harmonics** `P2` to `P10` at 2 to 10 times the fundamental. Those from half the sample rate
  on do not count: `notice: harmonic <k> above Nyquist, not counted`.
- **Noise** `N`: all bins that belong to no line, without 0 Hz.

| Figure | Formula | Unit |
|---|---|---|
| THD, total harmonic distortion | `100 sqrt((P2 + ... + P10) / P1)` | % |
| SNR, signal to noise ratio | `10 log10(P1 / N)` | dB |
| SINAD, signal to noise and distortion | `10 log10(P1 / (N + P2 + ... + P10))` | dB |
| SFDR, spurious free dynamic range | largest bin of the fundamental to the largest bin of the rest, harmonics included | dB |
| ENOB, effective number of bits | `(SINAD - 1.76) / 6.02` | bit |

ENOB assumes a sine over the full range of the converter. `6.02 b + 1.76` dB is the SINAD of an
ideal converter with `b` bits [3].

Sources:

1. J. W. Cooley, J. W. Tukey: An Algorithm for the Machine Calculation of Complex Fourier
   Series. Mathematics of Computation 19 (1965), 297-301.
2. F. J. Harris: On the Use of Windows for Harmonic Analysis with the Discrete Fourier Transform.
   Proceedings of the IEEE 66 (1978), 51-83.
3. W. R. Bennett: Spectra of Quantized Signals. Bell System Technical Journal 27 (1948), 446-472.

## Errors

| Code | Text |
|---|---|
| E1000 | `.fft: unknown signal '<signal>'` (before the run, exit 1) |
| E1002 | `.fft <signal>: <reason> (line <n>)` (before the run, exit 1) |
| E1005 | `error E1005: .fft <signal>: fund=<f> not between <a> and <b> Hz` (after the run, exit 1). The limits are the first bin and half the sample rate. Use a longer window or a larger `n`. |
| E1030 | `error E1030: .fft <signal>: only <n> samples in window, need 64` (after the run, exit 1). Use a smaller maximum step or a longer window. With `--steady-stop` also `error E1030: .fft <signal>: run ended at t=<s> s, before <s> s`: the window needs an earlier `to` ([steady.md](steady.md#measurements-after-an-early-end)). |
| E1031 | `error E1031: .fft <signal>: no fundamental found; set fund=<f>` (after the run, exit 1) |
| E1032 | `lohuwika: error E1032: --fft-out needs a .fft directive` (exit 2, nothing run) |
| E1073 | `.fft <signal>: needs the whole run, not with --record none` (exit 1, nothing run) |

With `.meas` the text begins with `.meas <name>` instead of `.fft <signal>`. An error of one
`.fft` line does not stop the others, and the waveform is written.
