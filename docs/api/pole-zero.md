# Poles and zeros (`.pz`)

Stability and shape of a linear circuit: the complex frequencies where its transfer function is infinite (poles) or 0
(zeros). Small signals at the DC operating point, as [`.ac`](ac-analysis.md). Ticket: LoHuWiKa#067.

```spice
* Low-pass with a resistor in series with the capacitor
V1 in 0 0
R1 in out 9k
R2 out a 1k
C1 a 0 1u
.pz in 0 out 0 vol pz
.end
```

```text
$ lohuwika run lag.cir
kind,real_hz,imag_hz
pole,-15.9154943092,0
zero,-159.154943092,0
```

## Line

`.pz <in+> <in-> <out+> <out-> vol|cur pol|zer|pz`

| Word | Meaning |
|---|---|
| `<in+> <in->` | nets of the input. They need no source of their own |
| `<out+> <out->` | nets of the output voltage |
| `vol` | the input is a voltage: transfer function V(out) / V(in). The poles are those with the input held by a source |
| `cur` | the input is a current: V(out) / I(in). The poles are those with the input open |
| `pol`, `zer`, `pz` | only poles, only zeros, both |

- **`vol` and a V source of the netlist:** a source directly between the two input nets is the input. Without one,
  `.pz` puts a source there, only for the poles and zeros, not for the operating point. All other sources are 0.
- One `.pz` line per netlist, not with `.tran`, `.dc`, `.ac`, `.noise`, `.step`, `.meas` or `.fft`. The
  words `ac <mag>` of sources have no effect.

## Output

- `kind` is `pole` or `zero`. `real_hz`, `imag_hz`: s / (2 π) in Hz. Multiply by 2 π for rad/s.
- Order: poles, then zeros. Each by rising magnitude, then real part, then imaginary part. A complex pair is two rows with
  exactly opposite imaginary parts. Multiple poles repeat.
- No poles or zeros, for example of a resistive divider: only the header, exit code 0.
- **Stable:** all poles have a negative real part. Otherwise a notice says how many do not.
- `-o`, `--record none` and `--op-out` work. `--save`, `--format bin` and `--thin` do not.

Messages on standard error, exit code 0:

| Text | Meaning |
|---|---|
| `notice: .pz: poles with a positive real part: <n>. The circuit is not stable` | the circuit oscillates or runs away |
| `notice: .pz: poles that are zeros too: <n>, first at <p> Hz. The output does not show them` | only with `pz`. Natural frequencies of the circuit that this input or this output does not see. Both rows stay in the table |
| `<file>:<line>: warning: <x>: z_vs_frequency and z_vs_current of part '<id>' have no effect: poles and zeros need constant elements, L and R of the model count` | a ferrite bead, see [Limits](#limits) |
| `notice: <l>: current <i> A above the last l_vs_current point (<i> A); inductance of the last point used` | a saturating inductor above its table |
| `warning: .pz: the pole at <p> Hz is not certain: rounding can move it by <x> %` | the relative error can be above 0.1 %. Typical for many equal poles in one loop |
| `warning: .pz: the pole at <p> Hz is not certain: rounding can move it anywhere` | the relative error can be 100 % or more |
| `warning: .pz: <n> more poles are not certain` | only the first 5 have a line of their own |
| `warning: .pz: the list of poles is not confirmed: a pole can be missing or wrong` | the check in step 5 below failed |
| `notice: .pz: rounding hides poles below <f> Hz: one there would be at 0`<br>`notice: .pz: rounding hides poles above <f> Hz: one there would be missing` | the check failed far away from all poles in the table, usually by terms that cancel |

The rows about certain, confirmed and hidden poles exist for zeros too. Uncertain poles and zeros stay in the table.

## Method

The small-signal circuit is `(G + s C) x = b`, with node voltages and branch currents in `x`. Poles are the roots of
`det(G + s C)`. Zeros are the roots of the same determinant with the input as one more unknown and `v(out) = 0` as one
more equation. So a zero does not depend on the size of a gain, and nothing is divided by a small number.

1. **Blocks:** the pattern of the matrix is split into its irreducible blocks. Stages behind ideal buffers become own
   blocks: eight equal ones give eight exact poles.
2. **Infinity and 0:** unknowns without `s` are eliminated until the number of rows is the number of finite roots, then the
   same for roots at 0. A value below the rounding error of its own terms counts as 0.
3. **First values:** eigenvalues of the matrix that is left (balancing, Hessenberg form, QR steps of Francis).
4. **Improvement:** each value is improved on the original values of the block with the method of Ehrlich and Aberth. The
   condition of each root gives its error.
5. **Check:** `s d/ds ln det` is computed at up to 49 places from below the smallest to above the largest root, then
   outwards to 1 µHz and 1 PHz. It must be the sum over the roots found. A missing, an additional or a doubled root
   shows here. If it does, steps 2 to 4 run again with other limits, at most three times. If no run passes, the first
   result is given with a warning or notice.

QR instead of QZ is enough here: after step 2 the matrix `C` is regular, and step 4 removes the errors that its inverse
makes.

## Limits

- **2000 nodes** (E1180): the eigenvalues need a full matrix. The time grows with the third power of the size:
  an RC ladder took 1.5 s with 500 nodes, 11 s with 1000 and 87 s with 2000 (median of 5 runs, release build, busy
  desktop computer). A mesh takes longer than a ladder.
- All limits of [`.ac`](ac-analysis.md#what-is-made-linear) apply: switches and state machines keep the state of the operating point, a
  circuit without an operating point has no poles. A net that only the `.pz` input would hold needs a DC path of its own.
- **Delays** (transmission as `exp(-s*T)`, own functions of the frequency) have no finite list of poles: E1182. Leave the
  delay out, or use [`.ac`](ac-analysis.md) or [`.loop`](loop-gain.md).
- The engine adds 1 pS to semiconductors, controlled current sources and op-amps. It can add poles far below 1 Hz.
- **Inductors with tables** ([which analysis uses which table](../parts/inductors.md)): `l_vs_current` counts at the
  operating point. The impedance tables of a ferrite bead have no effect, a warning says so: a table over the frequency has
  no poles. L and R of its model count, also at a high DC current, where the real bead has much less impedance. Compare with
  [`.ac`](ac-analysis.md), which uses the tables (LoHuWiKa#316).
- Models of parts have their own poles, often far above or below the ones you look for.
- **Below 1 µHz and above 1 PHz** nothing is checked: a pole or zero there can stand at 0 or be missing without a
  message. The same holds for an influence of the input that is smaller than 1e-13 of the
  parts that cancel in it: E1184.
- The error of a warning is only the rounding of the numbers. The tolerance of the parts is not in it.
- No comparison with ngspice or another simulator was made. The references of the tests are formulas, and a separate
  calculation with exact fractions.

## Errors

| Case | Text on standard error | Exit code | Report code |
|---|---|---|---|
| Too many nodes | `<file>:<line>: error E1180: .pz: <n> nodes, limit 2000` | 1 | E1180 |
| Unknown net | `<file>:<line>: error E1181: .pz: unknown node '<n>'` | 1 | E1181 |
| Delay or own function of the frequency | `<netlist>: error E1182: .pz: element <e> (model <m>) has a delay or an own function of the frequency: no finite list of poles and zeros` | 1 | E1182 |
| No solution, for example a loop of voltage sources | `<netlist>: error E1183: .pz: the circuit has no unique solution at any frequency, for example a loop of voltage sources with the input` | 1 | E1183 |
| Transfer function 0. With `pz` the table has the poles | `<netlist>: error E1184: .pz: the input has no influence on the output: no transfer function, no zeros` | 1 | E1184 |

E1040 and E1161 as for [`.ac`](ac-analysis.md#errors), with `.pz` in the text of E1161. Names in messages are lower case.

Rust: `lohuwika_core::sim::circuit::Linear::poles`, `Linear::zeros`, `lohuwika_spice::import::PoleZero`.
