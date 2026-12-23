# DC sweep (`.dc`)

Transfer curves and I-V curves: a value runs from start to stop, for each value the DC operating
point is computed. Ticket: LoHuWiKa#064.

```spice
* Divider
V1 in 0 10
R1 in mid 1k
R2 mid 0 1k
.dc V1 0 10 5
.meas dc half when v(mid) val=2.5 rise=1
.end
```

```text
$ lohuwika run div.cir
v1,v(in),v(mid),i(v1)
0,0,0,0
5,5,2.499999999,-0.002500000006
10,10,4.999999997,-0.005000000012
name | value | unit | min | max | result
half | 5     | V    | -   | -   | -
```

## Line

`.dc <source> <start> <stop> <incr> [<source2> <start2> <stop2> <incr2>]`

| Source | Changes |
|---|---|
| `V1`, `I1` | value of the voltage or current source, instead of its value or waveform. Source in a subcircuit: its full name as in the CSV |
| `param <name>` | the `.param` of the netlist file, as with `.step` |
| `temp` | temperature in degC. The models do not depend on it yet (LoHuWiKa#218): warning, all points are equal |

- With two sources the first one runs fastest. At most 1 000 000 points.
- A falling sweep needs a negative increment: `.dc V1 10 0 -1`.
- Other sources keep their value at t = 0.
- One `.dc` line per netlist, not with `.tran`, `.step`, `--mc` or `--wc`. `.op` next to it changes
  nothing; `--op-out` still writes the operating point of the netlist values.

## Output

- One column per swept value (`v1`, `rv`, `temp`), then the columns of the
  [transient CSV](transient.md): node voltages, currents of voltage sources and inductors.
  A parameter with the same name as the other swept value has the column `param(<name>)`.
- `--save`, `.save`, `.probe`, `--record checks`, `--record none` and `-o` work as for a transient.
  `--format bin` and `--thin` do not.
- Ratings and part limits are not checked, with one exception: a curve with `extrapolation = "error"` that
  is used outside of its data ends the run with exit code 3 after all points are written. The line is the
  one of [part limits](ratings.md#limits-a-part-declares) with the point instead of the time
  (`first at v1 = 5`, the first one on the side of the value); `--ratings warn` and `off` work as there.
  When the sweep stops at a later point, the lines of the points before come first, then the error of the
  point that failed; exit code 1.

## Method

- Each point starts from the solution of the point before, with the method of
  [`.op`](operating-point.md#method-and-values). A circuit with hysteresis keeps its state until its
  threshold: sweep up and down give different curves.
- Switches (`S`) follow their control voltage, with their hysteresis.
- A point that does not converge is tried again with 1 pF from every node to ground. The
  capacitance slows the change down and does not change the solution.

## `.meas dc`

`.meas dc <name> <function> ...`, limits with [`.check`](measurements.md#check). Only with one
source. A bound with a parameter (`max={rv/1000}`) uses its value in the netlist, also when `.dc` sweeps it.

| Function | Value |
|---|---|
| `max`, `min`, `avg`, `rms`, `pp` `<signal> [from=] [to=]` | over the swept value |
| `find <signal> at=<value>` | signal at this swept value |
| `when <signal> val=<v> rise\|fall\|cross=<n>` | swept value of the `n`-th crossing |

The measurement reads the curve from the lowest to the highest value, also in a falling sweep:
`rise` means that the signal rises with the swept value. Between two points the curve is a line.

## Errors

| Case | Text on standard error | Exit code | Report code |
|---|---|---|---|
| Point does not converge | `<netlist>: error E1041: .dc point <value> did not converge (<reason>)`; the CSV has all points before it | 1 | E1041 |
| Too many points | `<file>:<line>: error E1042: .dc gives <n> points, limit 1000000` (nothing run) | 1 | E1042 |
| Unknown source or parameter | `<file>:<line>: error E1043: .dc: unknown source '<s>'`, `unknown parameter '<p>'` (nothing run) | 1 | E1043 |
| A parameter value changes the nets, for example `rs` becomes 0 | `<file>:<line>: error: .dc: the circuit has other nets at <value> than in the netlist` | 1 | E1012 |

Rust: `lohuwika_core::sim::circuit::Circuit::sweep_point`, `lohuwika_spice::import::DcSweep`.
