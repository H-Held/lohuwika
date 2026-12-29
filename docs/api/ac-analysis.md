# Small-signal analysis (`.ac`)

Frequency response: gain, phase, bandwidth, filter curves. Every element is made linear at the DC
operating point, then one complex system is solved per frequency. Ticket: LoHuWiKa#065.

```spice
* Low-pass, corner at 1 kHz
V1 in 0 dc 0 ac 1
R1 in out 1k
C1 out 0 159.15n
.ac dec 1 100 10k
.meas ac f3db when mag_db(out)=-3
.save v(out)
.end
```

```text
$ lohuwika run rc.cir
freq_hz,mag_db(out),phase_deg(out)
100,-0.0432110668819,-5.71041694803
1000,-3.01016507189,-44.9991102296
10000,-20.0429466352,-84.2892306677
name | value   | unit | min | max | result
f3db | 992.142 | Hz   | -   | -   | -
```

## Lines

`.ac dec|oct|lin <points> <fstart> <fstop>`

| Kind | Frequencies |
|---|---|
| `dec` | `<points>` per decade from `fstart`, the last one at most `fstop` |
| `oct` | `<points>` per octave, as `dec` |
| `lin` | `<points>` in total with equal distance; 1 point: `fstart` |

- `0 < fstart <= fstop`, at most 1 000 000 points.
- **Sources:** `ac [<mag> [<phase>]]` on a `V` or `I` line, phase in degrees, defaults 1 and 0. Next to `dc`, a
  number or a waveform; with `ac` alone the DC value is 0. Of two `ac` values on a line the last one
  counts, as with `dc`. With `ac 1` the results are transfer functions.
  Without a `.ac` line these words are ignored with a warning, as before.
- One `.ac` line per netlist, not with `.tran`, `.dc`, `.step`, `--mc` or `--wc`. `.op` next to it changes
  nothing; `--op-out` still writes the operating point.
- [`.loop`](loop-gain.md) next to `.ac` gives the loop gain with its margins instead.
- [`.noise`](noise-analysis.md) is the noise analysis at the same operating point, [`.pz`](pole-zero.md) gives the
  poles and zeros.
- Large signals, distortion, several harmonics: [`.hb`](hb.md).

## Output

- Column `freq_hz`, then two columns per signal: `mag_db(<net>)` (20 log10 of the magnitude) and
  `phase_deg(<net>)` (above -180, up to 180). `--ac-format ri` gives `re(<net>)` and `im(<net>)`, in V or A.
- After the nets the currents of the [transient CSV](transient.md) and the signals of library parts:
  `mag_db(i(v1))`, `mag_db(s(xu1.v_target))`.
- 12 significant digits. A net without any signal, for example a supply, has the magnitude `-inf` dB and the
  phase 0. The same holds for a net that a library part shorts to ground, for example `x1.t_rise` of a
  `generic_motor_dc` without the feature `thermal`.
- `--save`, `.save`, `.probe`, `--record none` and `-o` work as for a transient. The names there stay
  `v(<net>)`, `i(<element>)`. `--format bin`, `--thin`, `--record checks` and `on-fail` do not work.
- Ratings and part limits are not checked (notice).

## What is made linear

The operating point is that of [`.op`](operating-point.md#method-and-values). One difference: switches (`S`)
follow their control voltage, as in a `.dc` sweep and right after the start of a transient. `.ic` has no effect.

| Element | Small signal |
|---|---|
| `R`, `C`, `L` | as they are; a saturating inductor has its inductance at the bias current. The windings of a [library part](library.md) with `coupling` are coupled, as in a transient |
| Ferrite bead | `L` and `R` with the impedance of [its tables](../parts/inductors.md#ferrite-bead) at the bias current |
| `V`, `I` | only the `ac` value; DC, waveforms and interference functions are 0 |
| `D`, `Q`, `M` | derivative of the current, and the junction capacitances (depletion and diffusion) at the bias voltage |
| `B`, `E`, `G` | exact derivative of the expression; `time` is constant, [just after 0](#time); the slope of `u`, `sgn`, `floor`, `ceil` is 0 |
| `laplace=` | H(j 2 pi f), with its delay |
| `S` | its resistance in the state it has |
| Library parts | their elements by the rows above. Noise sources are silent, state machines keep their state |

### Time

`time` has a value just after 0 (2.2e-308 s): greater than 0, but no ramp has moved yet. So
`time > 0 ? <running> : <start>` gives the running branch, as in a transient. Library parts use this form for a state
with a start value: the angle of a motor, the state of charge of a battery, the speed of a wind turbine. The operating
point itself is that at `time` = 0, with the start values: the wind turbine turns with `speed_start`.

The loss of charge of a battery has a kink at 0 A. Where charge and discharge differ (`eta_charge`, `peukert_k`), give
the source a DC current: at exactly 0 A the slope belongs to neither of them.

A device without a small-signal form, or with an infinite slope at the operating point, is an error (E1161),
never a 0.

## `.meas ac`

`.meas ac <name> <function> ...`, limits with [`.check`](measurements.md#check).

| Function | Value | Unit |
|---|---|---|
| `max`, `min`, `pp` `<signal> [from=<f>] [to=<f>]` | largest, smallest value, difference of both | of the signal |
| `find <signal> at=<f>` | signal at this frequency | of the signal |
| `when <signal>=<value> [rise\|fall\|cross=<n>] [from=<f>] [to=<f>]` | frequency of the `n`-th crossing, default `cross=1`. `val=<value>` is the same as `=<value>` | Hz |

- Signals: `mag_db(...)` (dB), `phase_deg(...)` (deg), `re(...)`, `im(...)` (V or A) of a net, of `v(<net>)`,
  `v(<a>,<b>)` or `i(<element>)`, whatever `--ac-format` is.
- Between two points the curve is a line over the logarithm of the frequency.
- **The phase is continuous here:** a jump by more than 180 degrees from one point to the next is taken as a
  full turn. So `when phase_deg(out)=-180` works although the CSV jumps to +180.
- A value that is not reached is `undefined`, with a warning.

## Errors

| Case | Text on standard error | Exit code | Report code |
|---|---|---|---|
| No source with an ac magnitude other than 0 | `<file>:<line>: error E1160: .ac: no source with ac magnitude` | 1 | E1160 |
| No small-signal form | `<netlist>: error E1161: .ac: element <e> (model <m>) has no small-signal model` | 1 | E1161 |
| No unique solution at a frequency, for example a lossless resonance | `<netlist>: error E1162: .ac: singular matrix at <f> Hz`; the CSV has all rows before it | 1 | E1162 |
| Wrong `--ac-format` | `lohuwika: error E1163: --ac-format must be db or ri` | 2 | - |
| No operating point | `<netlist>: error E1040: operating point did not converge (...)` | 1 | E1040 |

`<m>` is the model name of the netlist, or the letter of an element without one.

Rust: `lohuwika_core::sim::circuit::Circuit::small_signal`, `lohuwika_spice::import::AcSweep`.
