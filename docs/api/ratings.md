# Part ratings of `lohuwika run`

Finds parts that a run overloads: highest voltage, current and power per part, checked at
every time step. The results of the run do not depend on the limits.
Ticket: LoHuWiKa#070.

## Limits in the netlist

`<key>=<value>` after the value or the model, in any order, also with `{expression}`:

```spice
R1 a 0 100 pmax=0.25 pavg=0.1
D1 a k dfast vmax=100 imax=1
```

| Key | Limit | Unit |
|---|---|---|
| `vmax` | voltage | V |
| `imax` | current | A |
| `pmax` | power at any time | W |
| `pavg` | power averaged over the run | W |

Elements: R, C, L, D, Q, M, V, I. Every limit is a magnitude and must be above 0 (E1091).

| Element | Voltage | Current | Power |
|---|---|---|---|
| R, L, V, I, D | between its two nets | through it | voltage times current |
| C | between its two nets | `C * dv/dt`, mean of the time step | voltage times current |
| Q | collector to emitter | collector | `vce * ic + vbe * ib` |
| M | drain to source | drain | `vds * id` |

- The current of D, Q and M is that of the device law, without the charging current of the
  junction capacitances. Series resistances (`rs`, `rb`, `rc`, `re`) belong to the part.
- The first time step has no `dv/dt`: the current of a capacitor is 0 there.

## Limits of library parts

Table `[ratings]` of the part file ([SPEC 6.1](../../library/SPEC.md#61-ratings-ratings)),
same keys. They apply to the whole part: `vmax` between any two pins, `imax` into any pin,
`pmax` and `pavg` for the power into the part (sum over the pins). With `imax`, `pmax` or
`pavg` the circuit gets a 0 V source in series with each pin of the part; it is no result
column.

## Limits a part declares

LoHuWiKa#177. A library part knows the range in which it works: `[[limits]]` of the part file
([SPEC 6.2](../../library/SPEC.md#62-limits-limits)) and `abs_max_voltage`, `abs_min_voltage`
and `abs_max_current` of its pins. Outside of it the part may be destroyed (`damage`) or does
not work as specified (`malfunction`). The run then ends with an error, also without
`--ratings`. It goes on to the end and writes all results first. One line per violated limit,
sorted by first time:

```text
error E1470: x1 (generic_ldo_regulator): damage: vin.abs_max_voltage: 18 V above max 16 V, first at 0 s
```

- The value is the one furthest outside. The time is the first one on that side: a limit that is violated below
  `min` and above `max` gives one line for one side. A text of the part follows at the end after `: `.
- Checked at every time step of `.tran` and at the solution of `.op`.
- Rounding of the solver is no violation: up to 1e-9 of the limit, with a limit of 0 up to 1 uV (unit `V`) or
  1e-9 (other units).
- A value that is not a number, for example `sqrt(0 - V(p, n))` at a positive voltage, is a violation: nothing shows
  that the part works. The same holds for a `min` or `max` that is not a number. It is one line per limit, with the
  time of the first step without a number, and it comes before any other value outside:
  `x1 (my_part): damage: drop: value is not a number, max 0.5 V, first at 0 s`, or `drop: 3 V, max is not a number, ...`.
  `min_time` counts from the first step without a number to the first step with one. A `when` that is false hides it
  too; a `when` that is itself not a number counts as true.
- A run that stops with an error of the solver prints the violations until then before that
  error and keeps exit code 1. With `--cosim` and `--power` such a run prints none.
- `.step`, `--mc`, `--wc`: the lines are part of the messages of each run.
- JSON report: field [`limits`](report.md#json). HTML page: section "Part limits".
  [`lohuwika test`](test.md) fails the test.

## Output

This section is about the ratings `vmax`, `imax`, `pmax` and `pavg`.

After the run, on standard error, one row per exceeded limit:

```text
element | quantity | limit  | worst   | at  | time above
r1      | power    | 0.25 W | 1.000 W | 0 s | 0.001 s
```

- `worst`: highest magnitude of the run. `at`: first time above the limit. `time above`:
  total time above it. Between two time steps a straight line counts.
- `average power` has no `at` and no `time above`.
- Exactly the limit is no violation, nor is a value above it by less than 1e-9 of the limit
  (rounding of the solver).
- No limit exceeded: `ratings: no violations`. No limit given: no output.
- The whole run counts, also the time before `tstart` of `.tran`.

| `--ratings` | Table | Exit code | Limits a part declares |
|---|---|---|---|
| not given | yes | unchanged | `error E1470`, exit code 3 |
| `warn` | yes | unchanged | `warning W1470` with the same text, exit code unchanged |
| `strict` | yes, then `error E1090: <n> rating violations` | 3 with a violation | `error E1470`, exit code 3 |
| `off` | no check | unchanged | no check |

`<n>` counts the exceeded limits, not the peaks. A run that ends with exit code 1 stays at 1.

`.step`, `--mc` and `--wc`: the table is part of the messages of each run, `<n>` counts all
runs. `--record none` checks too. `.op` without `.tran` is not checked, a notice says so.
`lohuwika robust`, `test` and `report` do not check ratings; `test` checks the limits a part
declares.

## Errors

| Code | Text | Exit |
|---|---|---|
| E1090 | `error E1090: <n> rating violations` (last line, only with `--ratings strict`) | 3 |
| E1470 | `error E1470: <instance> (<part>): <effect>: <limit>: <worst> above max <max>, first at <time>` (or `below min <min>`, `value is not a number, max <max>`, `<worst>, max is not a number`) | 3 |
| W1470 | `warning W1470: ` and the same text (`--ratings warn`) | unchanged |
| E1091 | `<file>:<line>: error E1091: <element>: <key> must be > 0` (nothing run) | 1 |

E1090 explained: at least one part is used above its limit. Take a part with higher ratings,
or change the circuit.

E1470, W1470 explained: the circuit drives a library part out of the range its part file
declares. Change the circuit, take a part for this range, or correct the limit where it is a
parameter of the part (`v_ds_max=100`).

E1091 explained: a limit is a magnitude; 0 or a negative value would forbid any use.

## Not covered

Derating over temperature and limits between single pins (LIB-03), gate-source voltage.
