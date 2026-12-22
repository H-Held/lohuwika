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

## Output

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

| `--ratings` | Table | Exit code |
|---|---|---|
| `warn` (default) | yes | unchanged |
| `strict` | yes, then `error E1090: <n> rating violations` | 3 with a violation |
| `off` | no check | unchanged |

`<n>` counts the exceeded limits, not the peaks. A run that ends with exit code 1 stays at 1.

`.step`, `--mc` and `--wc`: the table is part of the messages of each run, `<n>` counts all
runs. `--record none` checks too. `.op` without `.tran` is not checked, a notice says so.
`lohuwika robust`, `test` and `report` do not check ratings.

## Errors

| Code | Text | Exit |
|---|---|---|
| E1090 | `error E1090: <n> rating violations` (last line, only with `--ratings strict`) | 3 |
| E1091 | `<file>:<line>: error E1091: <element>: <key> must be > 0` (nothing run) | 1 |

E1090 explained: at least one part is used above its limit. Take a part with higher ratings,
or change the circuit.

E1091 explained: a limit is a magnitude; 0 or a negative value would forbid any use.

## Not covered

Derating over temperature and limits between single pins (LIB-03), gate-source voltage.
