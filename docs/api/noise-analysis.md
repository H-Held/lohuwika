# Noise analysis (`.noise`)

Noise of amplifiers and filters: density at the output, the same noise as a signal of the input, and the noise over
a frequency range. Small signals at the DC operating point, as [`.ac`](ac-analysis.md). Ticket: LoHuWiKa#066.

```spice
* Low-pass: sqrt(k T / C) = 2.04 uV
V1 in 0 0
R1 in out 1k
C1 out 0 1n
.noise v(out) V1 dec 1 1k 10Meg
.end
```

```text
$ lohuwika run noise.cir
freq_hz,onoise_v_per_rthz,inoise_v_per_rthz
1000,4.07129187393e-09,4.07137223722e-09
10000,4.06335938786e-09,4.07137223722e-09
100000,3.44736529354e-09,4.07137223722e-09
1000000,6.39924956446e-10,4.07137223722e-09
10000000,6.47896964807e-11,4.07137223722e-09
integrated output noise: 1.84323e-06 V rms from 1000 Hz to 1e+07 Hz
```

## Lines

`.noise v(<out>[,<ref>]) <source> dec|oct|lin <points> <fstart> <fstop>`

- `v(<out>)` or `v(<out>,<ref>)`: the output voltage. `<source>`: a `V` or `I` source, the input. Its values do not
  matter for the noise, only for the operating point.
- Frequencies as for [`.ac`](ac-analysis.md#lines).
- `.temp <degC>`: circuit temperature, default 27. Thermal noise and operating point depend on it
  ([temperature.md](temperature.md)).
- One `.noise` line per netlist, not with `.tran`, `.dc`, `.ac`, `.step`, `.meas` or `.fft`.

## Output

| Column | Content |
|---|---|
| `freq_hz` | frequency |
| `onoise_v_per_rthz` | noise density at the output in V/√Hz |
| `inoise_v_per_rthz` | the same noise at the input: output noise divided by the gain. In V/√Hz for a `V` source, **in A/√Hz for an `I` source**; the name of the column stays |
| `onoise_v_per_rthz(<element>)` | only with `--noise-detail`: contribution of one element. The squares of these columns add up to the square of `onoise_v_per_rthz` |

- Standard error: `integrated output noise: <v> V rms from <f> Hz to <f> Hz`. Between two points the density is a line in
  a plot with logarithmic axes: exact for white and 1/f noise. Around a corner more points help: 10 per decade
  give the noise of an RC low-pass 0.1 % too low.
- Without a gain from the input to the output `inoise` is `inf`, with a notice. Exit code 0. A gain that is only the rounding
  of the calculation (below 1e-14 of the terms it is the sum of, or gone when the solution is refined) counts as none; a small real gain stays (LoHuWiKa#327).
- `-o`, `--record none` and `--op-out` work. `--save`, `--format bin` and `--thin` do not.

## Noise sources

All are noise currents without correlation. `I` is the current at the operating point, `k` = 1.380649e-23 J/K,
`q` = 1.602176634e-19 C.

| Element | Power density in A²/Hz |
|---|---|
| `R`, series resistances `rs`, `rb`, `re`, `rc`, switch `S` in its state | 4 k T / R |
| Diode | 2 q \|I\| |
| BJT | 2 q \|Ic\| from collector to emitter, 2 q \|Ib\| from base to emitter |
| MOSFET, channel | 4 k T γ gd0, with gd0 = kp W/L (Vgs - Vto) (1 + lambda Vds) and γ = 2/3 (1 + η + η²) / (1 + η), η = 1 - Vds / (Vgs - Vto), 0 in saturation. So 4 k T 2/3 gm in saturation, and the noise of a resistor at Vds = 0 |
| MOSFET, flicker | kf \|Id\|^af / f |
| [`VDMOS`](vdmos.md) | resistances and body diode as above, channel none (warning) |
| `C`, `L`, `V`, `I`, `B`, `E`, `G` | none |

- **`kf`, `af`:** parameters of the `NMOS` and `PMOS` model, defaults 0 and 1. The models have no oxide thickness, so
  there is no division by Cox L² here: `kf` = KF / (Cox L²) of a SPICE level 1 model. Other analyses ignore both.
- `kf` of diodes and BJTs is not supported (error, as before).

## Limits

- **Library parts** have only the noise of their resistors, diodes, transistors and switches. Expressions have none: an
  op-amp of the library has no input noise (notice). Put a resistor or a noisy source in front of it.
- Noise sources of library parts (`[model.noise]`) work in a transient only (notice with their names).
- Diode and BJT: no noise at zero current, although the slope there has 4 k T g. No avalanche noise.
- The thermal voltage is 25.85 mV at 27 degC. The diode follows the temperature, the BJT does not.
- The conductance of 1 pS that the engine adds to devices has no noise.
- No comparison with another simulator was made.

## Errors

| Case | Text on standard error | Exit code | Report code |
|---|---|---|---|
| Input is no V or I source | `<file>:<line>: error E1170: .noise: '<s>' is not an independent source` | 1 | E1170 |
| First frequency 0 or negative | `<file>:<line>: error E1171: .noise: fstart must be > 0` | 1 | E1171 |
| Unknown output net | `<file>:<line>: error E1000: .noise: unknown signal 'v(<net>)'` | 1 | E1000 |
| `--noise-detail` without `.noise` | `lohuwika: error: --noise-detail needs a .noise analysis` | 2 | - |

E1040, E1161 and E1162 as for [`.ac`](ac-analysis.md#errors), with `.noise` in the text. Names in messages are lower case.

Rust: `lohuwika_core::sim::circuit::Linear::noise`, `lohuwika_spice::import::NoiseSweep`.
