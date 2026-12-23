# Models from frequency data: `lohuwika fit rational`

An impedance or transfer curve over the frequency (network analyser, data sheet, field solver) becomes
a small subcircuit that runs in `.tran`. Ticket: LoHuWiKa#079.

```sh
lohuwika fit rational cap.csv --order 4 --passive -o cap.cir
```

```spice
capacitor from its measured impedance
.include cap.cir
I1 0 a pulse(0 1 0 50n 50n 1u 3u)
Xc a 0 cap
.tran 2n 10u
.end
```

## Data

CSV with one of these headers, frequencies rising. Empty lines and lines with `#` do not count.

| Header | Value |
|---|---|
| `freq_hz,re,im` | real and imaginary part, for an impedance in Ω |
| `freq_hz,mag_db,phase_deg` | size `20 * log10(...)`, for an impedance over 1 Ω, and phase in degrees |

## Options

| Option | Meaning |
|---|---|
| `--order <n>` | number of poles, 1 to 100; a complex pair counts twice. At least 3 · n points |
| `-o`, `--output <file>` | write the subcircuit. Its name is the file name without ending, in small letters, other characters become `_`. Without `-o`: only the report |
| `--form laplace\|rlc` | see [Subcircuit](#subcircuit), default `laplace` |
| `--kind impedance\|transfer` | `impedance` (default): two pins `p n`. `transfer`: `outp outn inp inn`, volt per volt |
| `--passive` | see [Passive models](#passive-models), only for an impedance |

**Order:** start small and raise it until the error is low enough. A capacitor with ESR and ESL
needs 1, every resonance 2 more.

## Report

```text
rational fit of order 3: 200 points from 10 to 1e+08 Hz, 4 iterations
rms error 7.49454e-11 dB, max error 4.7172e-10 dB at 1.60705e+06 Hz
largest phase error 5.72958e-05 deg at 10 Hz
poles (rad/s):
  -8333333.333 +- 81632645.98j
  -6.283185307e-05
constant: 0.009444444444
factor of s: 3.333333333e-10
passive: yes
real part at 2162 frequencies from 1e-08 to 1e+11 Hz: lowest 0.00490345 Ohm at 8112.54 Hz
subcircuit 'net' written to 'net.cir'
```

- The errors in dB compare the sizes, `20 * log10(|model| / |data|)`, over all points.
- `factor of s` of an impedance is an inductance in series. It is never negative.
- Poles without effect on any point (below 1e-9 of the value) are left out and counted.
- The report also stands as a comment in the subcircuit.

## Method

Vector fitting with relaxed pole relocation. Own code after the published method, no code of another program:

- B. Gustavsen, A. Semlyen, "Rational approximation of frequency domain responses by vector fitting",
  IEEE Transactions on Power Delivery 14 (3), 1999, pp. 1052-1061.
- B. Gustavsen, "Improving the pole relocating properties of vector fitting", IEEE Transactions on Power
  Delivery 21 (3), 2006, pp. 1587-1592.
- Smallest change of the residues for `--passive`, idea: B. Gustavsen, A. Semlyen, "Enforcing passivity
  for admittance matrices approximated by rational functions", IEEE Transactions on Power Systems
  16 (1), 2001, pp. 97-104.

Details:

- `H(s) = sum of r / (s - p) + d + s * e`; `s * e` only for an impedance.
- Every point counts with its relative error. So small and large values fit alike in dB.
- Start: weakly damped pairs at the frequencies of the points, and a real pole for an odd order.
- Poles on the right side go to the left side. So every pole of the model is stable. A curve that is itself
  unstable does not fit.
- A pole stays between 1e-6 times the lowest and 1e6 times the highest frequency. So an ideal
  capacitor has a leakage of about 1e6 times its impedance at the lowest frequency.
- The end: the error changes by less than 0.1 % in two steps, at most 50 steps. The best step counts.

## Subcircuit

Every real pole and every pair is a part of its own, in series. One quotient for all poles would lose
digits with a high order, and `laplace=` ends at order 20.

- **`laplace`:** one [`laplace=` source](laplace.md) of order 1 or 2 per part. A resistor in series
  measures the current of an impedance; a source takes its voltage back if the model has no such resistor.
- **`rlc`:** R ∥ C, R ∥ L, or (R + L) ∥ C ∥ R per part. A part that would need a negative value stands beside the
  path, from positive parts with controlled sources. The report counts these parts.
- Both give the same response.

## Passive models

A model that is not passive can give energy out of nothing, and a run with it can grow without end, even
with stable poles. The report says `passive: yes` or `passive: no`, with a warning for `no`.

- **Check:** the real part is not below 0 (within rounding, 1e-12 of the sum of the parts), and `d` and `e` are not
  below 0. Frequencies: 0, 100 per decade from 1e-3 times the lowest to 1e3 times the highest frequency of points and
  poles, 81 around every pair, and the lowest point of every valley between them.
- **`--passive`:** keeps the poles and changes residues, `d` and `e` as little as possible (relative error over
  all points) until the check passes.
- **Not guaranteed:** this is a dense grid, not a proof. A range below 0 that is narrower than the grid
  and shows no valley there is not found.
- The error can grow a lot if the data themselves are not passive (noise, wrong reference plane). Read the error
  in the report.

## Errors

| Code | Text | When |
|---|---|---|
| E1130 | `fit: <n> points too few for order <k> (need <3k>)` | lower order or more points |
| E1131 | `<file> line <n>: frequency not increasing` | also for the same frequency twice |
| E1132 | `<file> line <n>: <reason>` | unknown header, damaged line, frequency not above 0, value 0 (no level in dB: delete the line), size outside of 1e-30 to 1e30 |
| E1133 | `fit: output '<file>' is the input file` | nothing is written |

- Exit codes: 0 fit done, 1 input or output error, 2 invalid command line.
- `warning: fit did not converge; rms error <e> dB`: the best model is written. Try another order or check
  the data.

## Limits

- One curve per file. No S-parameters, no matrices of several ports.
- The model knows nothing outside of the data. Give data down to the lowest and up to the highest
  frequency that matters in the run.
