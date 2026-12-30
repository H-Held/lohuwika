# Loop gain (`.loop`)

Stability of control loops and power supplies: loop gain over the frequency, phase margin and gain
margin. The loop stays closed, so the operating point is the real one. Ticket: LoHuWiKa#239.

```spice
* T(s) = K / (s (1 + s / p2)), p2 = 1e6 rad/s, K = 2 p2 / 3
G1 a 0 x 0 1m
C1 a 0 1.5n
G2 0 y a 0 1m
R2 y 0 1k
C2 y 0 1n
* The probe: from the output y to the input x
Vp y x 0
.loop Vp
.ac dec 1 1k 1Meg
.end
```

```text
$ lohuwika run loop.cir
freq_hz,mag_db(loop),phase_deg(loop)
1000,40.5144059938,-90.3599891831
10000,20.4974659387,-93.5952731684
100000,-0.930492670709,-122.141907549
1000000,-35.5576578143,-170.956938906
phase margin: 60 deg at 91888.1 Hz
gain margin: none
```

## Lines

`.loop <probe>` next to one [`.ac`](ac-analysis.md#lines) line, which gives the frequencies.

- `<probe>`: a voltage source in series with the loop, normally with 0 V. It has to cut the whole loop: no second way
  for the signal around it. Neither end may be ground.
  In a subcircuit its name is `v.<instance>.<name>`, for example `v.x1.vp`.
- **Direction:** the signal runs from the first node to the second one, `Vp <output> <input> 0`. The wrong
  direction gives a wrong result. The program sees this in most cases and prints a notice.
- No source needs an `ac` value. Given ones have no effect.
- Not together with `.meas`, `.check` and `--save`. `.save` and `.probe` have no effect (notice).

## Output

- CSV as for `.ac`: `freq_hz`, `mag_db(loop)`, `phase_deg(loop)`, with `--ac-format ri` `re(loop)` and `im(loop)`.
- **Sign:** `T` is positive for a negative feedback, the closed loop has the factor `1 / (1 + T)`. A stable
  loop starts near 0 degrees (or -90 with an integrator), and -180 degrees at 0 dB is the limit of stability.
- Two lines on standard error, `none` without a crossing in the frequency range. The exit code stays 0.

| Line | Value | Several crossings |
|---|---|---|
| `phase margin: <v> deg at <f> Hz` | 180 degrees minus the magnitude of the phase, where the gain crosses 0 dB | the smallest value, and the number of crossings |
| `gain margin: <v> dB at <f> Hz` | minus the gain, where the phase crosses -180 degrees or another odd multiple of 180 | the value closest to 0 dB, and the number of crossings |

- The phase is continuous for the margins, also below -360 degrees. A first phase beyond 90 degrees counts as
  a lead only when the gain rises there by more than 10 dB per decade.
- The points of `.ac` only have to find a crossing. Its frequency is then calculated exactly.
- Between the points of `.ac` the phase is followed with at least 10 points per decade, and with more where it turns by
  more than 90 degrees from one to the next. These points are not in the CSV. So a sweep with few points gives the same
  margins (LoHuWiKa#327).

## Method

Double injection of R. D. Middlebrook, "Measurement of loop gain in feedback systems", International Journal of
Electronics 38 (1975). `y` is the first node of the probe, `x` the second one. The circuit is linear as
for [`.ac`](ac-analysis.md#what-is-made-linear), all other sources are 0.

1. Voltage: the probe has 1 V. `Tv = -v(y) / v(x)`.
2. Current: the probe has 0 V, 1 A flows from ground into `x`. `Ti = i(y) / i(x)`, both currents into the circuit.
3. `T = (Tv Ti - 1) / (Tv + Ti + 2)`

So the result does not depend on the impedances on the two sides of the probe. With the admittances of the
opened loop between `x` and `y`: `T = (y21 - y12) / (y11 + y22 + 2 y12)`.

## Limits

- **Signal in both directions:** the method takes the passive way from `y` back to `x` (`y12`) out of the loop
  gain. Other methods, for example that of Tian, count it. Both agree where the signal has one direction, for example
  at the output or the input of an amplifier. Put the probe there.
- **Ground:** voltages count against node 0. A loop whose return path is not node 0 (floating controller)
  gives a wrong value.
- **More loops:** one probe sees one loop, with all other loops closed. Margins of a single loop say nothing about
  the stability of the others.
- **Several crossings** (conditionally stable loops): a positive margin is no proof of stability. Look at the whole curve.
- **Resonances** narrower than the distance of two points (at most a tenth of a decade) can be missed, also their
  crossings, and a phase that turns by about 360 degrees or more between two points, for example by a long delay. Take
  more points.
- **Switching converters:** the circuit is linear at one operating point with fixed switches. Use an averaged
  model of the converter.
- All limits of [`.ac`](ac-analysis.md) apply too. No comparison with another simulator was made.

## Errors

| Case | Text on standard error | Exit code |
|---|---|---|
| Unknown probe | `<file>:<line>: error E1000: .loop: unknown signal '<probe>'` | 1 |
| Not a voltage source | `<file>:<line>: error: .loop: '<probe>' is not a voltage source` | 1 |
| One end is ground | `<file>:<line>: error: .loop: '<probe>' ends at ground, it is not in a loop` | 1 |
| No frequencies | `<file>:<line>: error: .loop: needs a .ac line for the frequencies` | 1 |
| Option `--save` | `lohuwika: error: --save cannot be used with .loop` | 2 |

The errors [E1161, E1162 and E1040](ac-analysis.md#errors) of `.ac` apply too; no loop gain at a frequency is E1162.

Rust: `lohuwika_core::sim::circuit::Linear::loop_gain`, `lohuwika_spice::import::LoopProbe`.
