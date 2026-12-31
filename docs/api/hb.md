# Harmonic balance (`.hb`)

The periodic steady state of a circuit with periodic sources, as amplitude and phase of every harmonic. No start-up has
to be simulated: useful for rectifiers, amplifiers with distortion, mixers and circuits that need thousands of periods to
settle. Ticket: LoHuWiKa#083.

```spice
* Diode clipper
V1 in 0 SIN(0 5 1k)
R1 in out 1k
D1 out 0 DM
D2 0 out DM
.model DM D(IS=1e-14 N=1)
.hb 1k 80
.end
```

```text
$ lohuwika run clipper.cir
harmonic,freq_hz,in_mag,in_phase,out_mag,out_phase,i(v1)_mag,i(v1)_phase
0,0,0,0,0,0,0,0
1,1000,5,-90,0.866747340578,-90,0.00413325265942,90
2,2000,0,0,0,0,0,0
3,3000,0,0,0.263892860879,-90,0.000263892860879,-90
...
```

## Line

`.hb <f0> <harmonics>`

| Word | Meaning |
|---|---|
| `<f0>` | frequency of the first harmonic in Hz, above 0. All sources must repeat with the period 1 / f0 |
| `<harmonics>` | number of harmonics, 1 to 1000. The table has one row more: harmonic 0 is the mean value |

- One `.hb` line per netlist, not with `.tran`, `.dc`, `.ac`, `.noise`, `.pz`, `.step`, `.meas`, `.check` or `.fft`.
- **Two frequencies**, for example of a mixer: take their largest common divisor as `f0`. 10 kHz and 11 kHz: `.hb 1k 40`.

## Output

- `<net>_mag`, `<net>_phase`: `v(t)` is the sum of `mag * cos(2 π k f0 t + phase)`. `mag` is the peak value, not the
  effective one. `phase` is in degrees, as in [`.fft`](fft.md): a sine has -90. Harmonic 0 has the phase 0, or 180 for a negative mean
  value.
- Currents as `i(v1)_mag`, `i(v1)_phase`; `.save`, `--save` and `.probe` choose the columns.
- **`--hb-time <file>`** also writes one period from 0 to 1 / f0 as CSV, with the columns of a transient (`time`, `v(out)`,
  ...). It is the sum of the harmonics of the table, at 4 or more points per harmonic and side. A corner of the waveform
  needs more harmonics than its first harmonics do: the clipper above has at most 10 % error at one point with 20
  harmonics, 0.6 % with 80, 0.03 % with 200.
- **Time 0** is a multiple of the period long after the start of all sources. A delay of a source shifts its phase, but
  the time before it does not count.
- `-o`, `--record none` and `--op-out` work. `--format bin`, `--thin`, `--window` and the other `--record` modes do not.

Messages on standard error, exit code 0:

| Text | Meaning |
|---|---|
| `warning: .hb: too few harmonics: with twice as many, a harmonic of <signal> changes by <x> % of the largest one` | above 0.2 %. Take more harmonics |
| `notice: .hb: a harmonic of <signal> above the last one of the table has <x> % of the largest one` | above 1 %. The rows are good, but `--hb-time` misses this part. Normal for square waves |
| `warning: .hb: the accuracy is not known: there is no solution with twice as many harmonics to compare with` | the second solution did not converge or needs too much memory |
| `notice: .hb: not checked whether the steady state is stable: <reason>` | step 5 below was not possible |

## `.hb`, shooting or transient

| Circuit | Take |
|---|---|
| Weak distortion, amplifiers, mixers, few harmonics | `.hb` |
| Filters with a high Q, slow bias circuits | `.hb`: the time to settle does not matter |
| Delay lines | `.hb`: exact at every harmonic |
| Rectifiers with a soft current | `.hb` with 50 or more harmonics, or [shooting](shooting.md) |
| Converters with switches, sharp edges, gate drivers | [shooting](shooting.md) or a transient. An edge has harmonics that fall only with 1 / k |
| State machines, circuits with a frequency of their own (oscillators), subharmonics | transient |

## Method

1. **Start:** the DC operating point, as [`.op`](operating-point.md).
2. **Sources** become exact Fourier coefficients. An edge has no error of a time grid.
3. **Newton's method** solves Kirchhoff's laws for all harmonics together. Linear parts, coupled inductors and delays are exact
   in the frequency domain. Nonlinear parts (also junction
   charges, `charge` elements and `ddt()` of library parts, saturating inductors) are evaluated at samples
   over one period, at least 4 for each of the `2 n + 1` numbers of a signal, and transformed back by FFT. The current of a
   junction grows at most by the factor that the linear step asks for.
4. If 15 steps from the operating point do not converge, the other 85 start from the fifth period of a transient.
5. **Check of the solution:** the equations also have solutions that no real circuit shows, for example a Schmitt trigger that
   never switches. So a transient of 20 periods starts in the solution. If its last period is more than 30 % away in a node, there is
   no result (E1157).
6. **Check of the accuracy:** a second solution with twice as many harmonics. The table keeps the number you asked for.

The last Newton step is at most a thousandth of `reltol` and `abstol` of `.options`; a tenth where only leakage
currents hold a node.

## Limits

- **What a check cannot see:** a circuit that leaves the solution slower than about a third per period passes step 5. Two
  stable states: the result is the one near the operating point.
- **Not supported** (E1154): gate drivers with delays, drivers and loads with a schedule, state machines, power monitors,
  devices with an own function of the frequency.
- **Not periodic** (E1153): damped sines, PWL and file sources, pulses with a count or without a period, sines without a frequency, mains
  with dips, surge, burst and ESD. A formula with `time` is compared with itself up to 10000 periods later.
- **Switches** use the mean conductance around each sample. Two switches that change at the same time can both conduct a part of one sample:
  the current spike is wrong, and the warning about too few harmonics shows it.
- **Ferrite beads** use the inductor and the resistor of the part, as a transient does, not the tables of `.ac`. A warning says
  so, also for `l_vs_current` of coupled windings.
- `.options linexact` has no effect.
- A pulse with edges of length 0 has ideal edges here. In a transient they get a length.
- **Resonance without losses** exactly at a harmonic has no solution (E1155). Near to it the result is finite, but a real
  circuit would need forever to get there.
- **Memory:** at most 1 GiB (E1156). The matrix of all nodes times all harmonics is never built: each harmonic is a small sparse
  matrix, and only the elements whose slope changes over the period are coupled.
- **Time:** median of 5 runs, release build, on a busy desktop computer with 4 cores: the clipper above 0.17 s, a transistor
  amplifier with 10 harmonics 0.05 s, a rectifier with 50 harmonics 0.21 s, a buck converter with 100 harmonics 0.9 s, a mains
  bridge with 100 harmonics 13 s. Both checks (steps 5 and 6) are part of it. A transient of 10 periods
  of the mains bridge needs 0.2 s, so do not take `.hb` for such a circuit. Its
  stability check ends without an answer after 50000 time steps, and the run says so.
- No comparison with ngspice or another simulator was made. The references of the tests are formulas, long transients
  and shooting.

## Errors

| Case | Text on standard error | Exit code | Report code |
|---|---|---|---|
| No convergence in 100 Newton steps | `<netlist>: error E1150: .hb did not converge (residual <r>)`, then `hint: try more harmonics or shooting (030)` | 1 | E1150 |
| Number of harmonics | `<file>:<line>: error E1151: .hb harmonics must be 1 to 1000` | 1 | E1151 |
| Frequency of a source | `<netlist>: error E1152: source <s> frequency <f> is not a harmonic of <f0>`<br>`<netlist>: error E1152: source <s> frequency <f> is harmonic <k> of <f0>, above the <n> harmonics of .hb` | 1 | E1152 |
| Source that does not repeat | `<netlist>: error E1153: source <s> does not repeat with <f0> Hz: <reason>`, for a pulse without a period and a sine without a frequency `<file>:<line>: error E1153: ...` | 1 | E1153 |
| Part without a periodic form | `<netlist>: error E1154: .hb: element <e>: <what> is not supported` | 1 | E1154 |
| Direct voltage or current that is free | `<netlist>: error E1155: .hb: the direct voltages or currents are not unique: <names>. ...` | 1 | E1155 |
| Resonance without losses at a harmonic | `<netlist>: error E1155: .hb: no unique solution at harmonic <k> (<f> Hz): <names>. ...` | 1 | E1155 |
| Too large | `<netlist>: error E1156: .hb: <n> harmonics of this circuit need <m> MiB, limit 1024 MiB` | 1 | E1156 |
| The circuit leaves the solution | `<netlist>: error E1157: .hb: the circuit does not stay in the steady state found: after 20 periods of a transient <node> differs by <x> %` | 1 | E1157 |

- `<r>` is the largest change in the last Newton step, in units of the tolerance. A last line names its node.
- E1040 when there is no operating point, as for [`.ac`](ac-analysis.md#errors). Names in messages are lower case.

Rust: `lohuwika_core::sim::circuit::Circuit::harmonic_balance`, `lohuwika_spice::import::HarmonicBalance`.
