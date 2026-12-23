# Measurements and checks (`.meas`, `.check`)

Measure values on the transient result and put limits on them, so that a CI
job fails when the circuit misses its spec. Ticket: LoHuWiKa#054. Report files
(JSON, JUnit): [report.md](report.md) (LoHuWiKa#055).
Limits at a time or over a window, per project test: `lohuwika test`,
[test.md](test.md) (LoHuWiKa#141).

```spice
* RC low-pass, tau 1 ms, 5 V step at 1 ms
V1 in 0 pulse(0 5 1m 1n 1n 1 2)
R1 in out 1k
C1 out 0 1u
.tran 10u 20m
.meas tran vmax max v(out)
.meas tran rise trig v(out) val=0.5 rise=1 targ v(out) val=4.5 rise=1
.check vmax min=4.9 max=5.1
.check rise max=2.5m
.end
```

```text
$ lohuwika run rc.cir -o rc.csv
name | value     | unit | min | max    | result
vmax | 5         | V    | 4.9 | 5.1    | PASS
rise | 0.0021972 | s    | -   | 0.0025 | PASS
```

## `.meas tran`

Subset of the LTspice syntax. Names and keywords are not case sensitive.
`.measure` is the same as `.meas`. This section: `tran`.

| Form | Value | Unit |
|---|---|---|
| `.meas tran <name> max <signal> [from=<t>] [to=<t>]` | largest value in the window | V or A |
| `.meas tran <name> min <signal> [from] [to]` | smallest value | V or A |
| `.meas tran <name> avg <signal> [from] [to]` | integral / window length | V or A |
| `.meas tran <name> rms <signal> [from] [to]` | root of the mean square | V or A |
| `.meas tran <name> pp <signal> [from] [to]` | `max` − `min` | V or A |
| `.meas tran <name> integ <signal> [from] [to]` | integral over the window | V*s or A*s |
| `.meas tran <name> find <signal> at=<t>` | value at time `t` | V or A |
| `.meas tran <name> trig <signal> val=<v> rise\|fall\|cross=<n> targ <signal> val=<v> rise\|fall\|cross=<n>` | target time − trigger time (rise time, delay, period) | s |
| `.meas tran <name> duty <signal> val=<v> [from] [to]` | time above `val` in % between the first and the last rise through `val` (whole periods) | % |
| `.meas tran <name> i_step i(<element>) at=<t> window=<w>` | mean current in `w` after `t` minus the mean in `w` before `t`: change after an event, negative for a drop | A |
| `.meas tran <name> i_peak i(<element>) [from] [to]` | largest absolute current | A |
| `.meas tran <name> thd\|snr\|sinad\|sfdr\|enob <signal> [from] [to] [n=<points>] [window=rect\|hann\|blackman] [fund=<f>]` | figure of the spectrum, see [fft.md](fft.md) | %, dB or bit |

Function names for search: `max`, `min`, `avg`, `rms`, `pp`, `integ`, `find`,
`trig`, `duty`, `i_step`, `i_peak`, `thd`, `snr`, `sinad`, `sfdr`, `enob`.

- Signals: `v(<net>)`, `v(<a>,<b>)` (= `v(a) − v(b)`), `i(<element>)`,
  `i(<instance>.<pin>)` ([pin currents](#pin-currents)).
  Currents: the currents of the CSV (voltage sources, inductors, B sources,
  LEDs, supply of parts with [power states](power.md)) and resistors (`(v(a) − v(b)) / R`). Other currents (e.g. of a
  capacitor) are E1000.
- Window: default the whole `.tran` range (`tstart` to `tstop`); `from` and
  `to` must lie inside it, `from` < `to`. `trig`/`targ` always look at the
  whole range.
- Between samples the curve is a straight line (as in a plot of the CSV):
  window ends, `find` and crossing times are interpolated; integrals are exact
  for straight segments.
- `rise=<n>`: the n-th crossing of `val` upward, `fall` downward, `cross`
  either way; `n` from 1.
- Values use the SI suffixes of other netlist values (`2m`, `4.5`, `1meg`).

For a DC sweep: [`.meas dc`](dc-sweep.md#meas-dc). For a frequency response: [`.meas ac`](ac-analysis.md#meas-ac).

## Expressions

LoHuWiKa#220. `max`, `min`, `avg`, `rms`, `pp`, `integ` and `find` take an expression in braces
instead of a signal: power, energy, efficiency.

```spice
* RC low-pass: loss in R1
V1 in 0 pulse(0 5 1u 1u 1u 1 2)
R1 in out 1k
C1 out 0 10n
.tran 0.1u 200u
.meas tran p_max max {v(in,out)*i(r1)}
.meas tran e_r1 integ {v(in,out)*i(r1)}
.meas tran r_dc avg {v(in,out)/i(r1)} from=3u to=20u
.end
```

```text
$ lohuwika run rc.cir -o rc.csv
name  | value       | unit | min | max | result
p_max | 0.02264     | W    | -   | -   | -
e_r1  | 1.20963e-07 | W*s  | -   | -   | -
r_dc  | 1000        | Ohm  | -   | -   | -
```

- Allowed: `v(<net>)`, `v(<a>,<b>)`, `i(<element>)`, numbers, parameters of `.param`,
  `+ - * / ^`, `abs(x)`, `sqrt(x)`, parentheses. Others: E1002. `x^y` is `|x|^y`, as in B
  sources. At least one signal.
- The expression is computed at the accepted time points; between them the curve is a straight
  line, as for a signal. So `integ` is the trapezoidal integral of the product.
- Unit: `V`, `A`, `W`, `Ohm` (with `integ`: `W*s` and so on), else `-`, also for a sum of
  different units.
- Division by zero at a time point the window uses (the points next to its ends included):
  E0530, no table, exit 1. Choose `from` and `to` so that the divisor is not 0. With `--mc` and
  `--wc` such a run counts as undefined.
- `trig`/`targ`, `duty`, `i_step`, `i_peak` and the figures of the spectrum take only a signal.

## Pin currents

`i(<instance>.<pin>)` is the current into a pin of a subcircuit (`X`) or of a
[library part](library.md), positive into the part. Pin: name in `.subckt` or in the part.
Instances inside instances: `i(x1.x2.p)`.

```text
.probe i(x1.vcc)
.meas tran i_max max i(x1.vcc)
.check i_max max=0.1
```

- `.probe i(<instance>.<pin>) ...` adds a column to the CSV. `.meas`, `.fft`, `.save`, `--save`
  and `--report-signals` add the column of their signal too. The column is after the other
  currents.
- Nothing is added to the circuit: all other columns keep their bytes. The value is that of a
  0 V source in series with the pin, to 1e-9 relative and 1e-12 A. Large capacitances at very
  short steps (100 uF at 35 ns) reach the rounding limit of both.
- The sum over all pins of an instance is 0, except: the instance uses node `0` inside, or a
  net of it is used outside. At t = 0 the operating point has 1 pS from every node to ground.
- Name used twice: `i(x1.l1)` is the element `L1` of a library part, not its pin `l1`.
- A pin that is one node with another pin or ground inside a library part has no defined
  current: E0522.
- Not in `lohuwika test` files and not in the expression of an element (`B`, `E`, `G`).

## `.check`

`.check <name> [min=<v>] [max=<v>]`: limits on the measurement `<name>`. At
least one of both; bounds included. One `.check` per measurement.

## Output

After the run, on standard error (the CSV on standard output or `-o` is
unchanged):

1. `warning: .meas <name>: <reason>` for each undefined measurement without
   `.check`. Reasons: `trig not reached`, `targ not reached`,
   `period not reached (fewer than 2 rises)`, `value not finite`. With `--steady-stop` also
   `run ended at t=<s> s, before <s> s`, for measurements with `.check` too
   ([steady.md](steady.md#measurements-after-an-early-end)).
2. Table `name | value | unit | min | max | result`, one row per `.meas` in
   netlist order. Values with 6 significant digits, `undefined` when not
   reached. `result`: `PASS`, `FAIL` (outside the limits, or undefined), `-`
   (no `.check`).
3. If a check failed, last line `error E1001: <n> of <m> checks failed`.

No `.meas`: no table. Netlist or simulation error: no table.

## Pass/fail mode: `--record none`

LoHuWiKa#196. `lohuwika run --record none <netlist>`: no waveform. Each row goes
to the `.meas` lines while the run goes and is dropped. Peak memory does not
grow with the simulated time (RC netlist, 2 s at 1 µs: 407 MB with the CSV,
5 MB with `--record none`).

- Output: warnings, the table and the exit code as above. No CSV on standard
  output, no file.
- Values: the same bits as a normal run (same operations in the same order).
- Default `--record all`: every row, unchanged.
- `.step`, `--mc`, `--wc`: only the step table or the statistics and yield.
- Every function streams except `duty`, `thd`, `snr`, `sinad`, `sfdr` and `enob`: `duty` needs
  the samples between the first and the last rise, and the last rise is known only at the end;
  the others need the whole window. They are refused before the run (E1073). `find ... at=` late in the run and
  `trig`/`targ` over long spans work.
- Not with `-o` (E1074), `--save`, `--format`, `--digits`, `--thin`,
  `--op-out`, `--cosim`, `--events`, `--power`, `--reuse` (usage error, exit
  2). Stored results are off (`cache: off for --record none`).
- Library parts with power states: no time and energy per state in the report
  files (notice).

## Exit codes of `lohuwika run`

| Code | Meaning |
|---|---|
| 0 | run ok, all checks pass (or no check) |
| 1 | netlist error (also E1000, E1002 to E1004), failed simulation, or operating point not converged (E1040, [operating-point.md](operating-point.md)) |
| 2 | invalid command line |
| 3 | run ok, at least one `.check` failed (E1001), or a part rating exceeded with `--ratings strict` (E1090, [ratings.md](ratings.md)) |

## Errors

Netlist errors stop before the simulation; format
`<file>:<line>: error Exxxx: <text>`.

| Code | Text |
|---|---|
| E0520 | `unknown instance in i(): <instance>` |
| E0521 | `instance <instance> has no pin <pin>` |
| E0522 | `pin <pin> of instance <instance> is one node with another pin or ground inside the part: its current is not defined` |
| E0530 | `error E0530: .meas <name>: division by zero at t=<s>`; with `.step`: `error E0530: step <k>: .meas ...` (after the run, exit 1, no table) |
| E1000 | `.meas <name>: unknown signal '<signal>'` |
| E1001 | `error E1001: <n> of <m> checks failed` (last line, exit 3) |
| E1002 | `.meas <name>: <reason> (line <n>)` or `.check <name>: <reason> (line <n>)`; reasons e.g. `empty window`, `unknown function '<f>'`, `needs min=<v> or max=<v>`, `min above max`, `checked twice (lines <a>, <b>)` |
| E1003 | `.meas '<name>' defined twice (lines <a>, <b>)` |
| E1004 | `.check '<name>': no such .meas` |
| E1073 | `<file>:<line>: error E1073: .meas <name>: needs the whole run, not with --record none` (exit 1, nothing run) |
| E1074 | `lohuwika: error E1074: --record none writes no file` (exit 2, nothing run, no file) |

E1005, E1030 and E1031 of the figures of the spectrum: [fft.md](fft.md). E1006 to E1009 are free
for later measurement errors.

See also: [CLI usage](../../README.md), [changelog](../../CHANGELOG.md).
