# Part parameters from a measurement: `lohuwika fit <netlist>`

`lohuwika fit` changes parameters of library parts until the simulation matches a measurement. It also says
how good the match is and which values the data do not give. Ticket: LoHuWiKa#013.

```sh
lohuwika fit motor.cir --library library --measurement run.csv \
  --param X1.r_winding --param X1.k_e --param X1.inertia=1u..1m \
  --target "i(X1.Lw)=current" --target "v(X1.omega)=speed" -o report.json
```

```text
time[ms],current[A],speed[rpm]
0,0,0
2.5,3.41,78
...
```

```text
fit of 3 parameters to 200 points: converged after 7 iterations, cost 0.03569399036
X1.r_winding = 3.297071121 (standard error 0.00310528604, start 2)
X1.k_e = 0.02099741405 (standard error 1.708845083e-05, start 0.01)
X1.inertia = 2.199031879e-05 (standard error 2.154717326e-08, start 1e-05)
i(X1.Lw) against current: rmse 0.0142772222 A, nrmse 0.00970082154, r2 0.9997610339
v(X1.omega) against speed: rmse 3.839203261 rad/s, nrmse 0.009184988474, r2 0.9992949634
```

`lohuwika fit rational` is another command: [fit-rational.md](fit-rational.md). A netlist file with the name
`rational` needs a path: `lohuwika fit ./rational ...`.

## Options

| Option | Meaning |
|---|---|
| `--library <dir>` | part library, at least one; as for `run` ([library.md](library.md)) |
| `--measurement <csv>` | measurement file with units ([SPEC section 19](../../library/SPEC.md)) |
| `--param <inst>.<param>[=<min>..<max>]` | parameter to fit, may repeat. Without bounds: `min` and `max` of the part. Numbers as in a netlist, e.g. `1m` |
| `--target <probe>=<column>` | result column of `run` and the column of the measurement it must match, may repeat |
| `--weight <column>=<w>` | factor of the squared error of this column, above 0 (default 1) |
| `--max-iter <n>` | most iterations (default 50) |
| `-o`, `--output <file>` | write the [report](#report) as JSON |
| `--write-params <file>` | write the fitted values as TOML. The file must not exist |

- The fit starts at the values of the netlist, or at the defaults of the part. It finds the best values **near the
  start**. A bad start can end in a wrong minimum: look at `nrmse`.
- The netlist needs `.tran` that covers the whole measurement. `.step` is not possible.
- Netlist, measurement and library are only read. An output that is one of them is refused.
- First look at the netlist with `lohuwika run`: messages of the netlist show there in full.

**Units:** `v(net)` is in V, `i(element)` in A, `s(inst.signal)` in the unit of the signal. The column is converted.
Inner nets and elements of a part (`v(X1.omega)`, `i(X1.Lw)`) can stand for any quantity: the column counts in SI units
(rad/s, N\*m, K).

## Method

- Bounded Levenberg-Marquardt; sources in `crates/lohuwika-math/src/levenberg.rs`. Parameters with `min` above 0 are
  searched on a logarithmic scale.
- Residual of a target: `(simulated - measured) / s`, `s` = RMS of the measured column, at least 1e-12.
  `cost` = sum of the squares over all points and targets, times the weights.
- The simulation is interpolated linearly at the times of the measurement.
- Derivatives come from two runs per parameter, 0.1 % up and down. These runs go at once on all allowed cores. The result
  is the same for every number of cores.
- A trial value whose simulation fails is not taken; the step gets smaller.
- **End:** `converged` when the cost changes by less than 1e-10 (relative) in 3 steps in a row, or when the step is below
  1e-10 (relative) and the derivatives promise no more either.

## Report

```json
{
  "fit_report": 1,
  "points": 200,
  "parameters": [
    {"name": "X1.r_winding", "start": 2.0, "value": 3.297, "min": 0.001, "max": 100000.0,
     "std_err": 0.0031, "at_bound": false, "identifiable": true, "reason": null}
  ],
  "targets": [
    {"probe": "i(X1.Lw)", "column": "current", "unit": "A", "weight": 1.0,
     "rmse": 0.0143, "nrmse": 0.0097, "r2": 0.9998}
  ],
  "iterations": 7,
  "cost": 0.0357,
  "stop_reason": "converged",
  "identifiable": true
}
```

- `min`, `max`: `null` without a limit. `rmse` is in `unit`; `nrmse` = `rmse` / RMS of the measured column. `r2` is `null`
  when all measured values are the same.
- `std_err`: from `(J^T J)^-1` times the variance of the residuals. It is a **linear estimate** for independent random errors.
  It knows nothing about errors of the model or of the meter. `null`: the data do not give the value.
- `stop_reason`: `converged`, `max_iter` (error E0295) or `step_too_small` (warning W0291).

## Values the data do not give

Each such parameter gives W0290 and a line with the reason, `identifiable: false` in the report, and a comment in the file of
`--write-params`. The exit code stays 0. **Do not use such a value.**

| Reason | When | What helps |
|---|---|---|
| at a bound | the value is within 1e-6 (relative) of `min` or `max` | wider bounds, or a better model |
| no influence | the targets do not change with it, for example a parameter of a feature that is off | leave it out, or measure something that depends on it |
| another parameter can make up for it | the condition number of `J^T J` (columns scaled to size 1) is above 1e12, or the difference is below the error of the derivatives | fix one of them, or measure more |
| standard error above a factor of e | only on the logarithmic scale | more or better data |

A poor match is not an error: `nrmse` far above the noise of the measurement means that the model or the bounds do not fit.

## `--write-params`

```toml
# Fitted values by 'lohuwika fit'

[[instances]]
name = "X1"
part = "generic_motor_dc"
params = { r_winding = 3.3, k_e = 0.021 }
```

Form of [SPEC section 17](../../library/SPEC.md). `lohuwika run` does not read it yet: copy the values into the netlist. The file is
not written when the fit does not converge. A name that cannot be written stops before the fit:
`lohuwika: error: cannot write '<file>'`, exit code 1.

## Errors

| Code | Text | When |
|---|---|---|
| E0290 | `unknown instance '<inst>'`, `unknown parameter '<p>' for instance '<inst>'` | `--param` names something the netlist or the part does not have |
| E0291 | `parameter '<inst>.<p>' is not adjustable` | the part fixes it, or it is no real number (`: type integer, a fit needs real`) |
| E0292 | `measurement column '<c>' not found in '<file>'`, `probe '<p>' not found` | `--target`; probes are the columns of `lohuwika run` |
| E0293 | `<n> measurement points for <m> parameters (need at least <m+1>)` | rows of the measurement |
| E0294 | `bounds of '<inst>.<p>': min >= max`, `bounds of '<inst>.<p>': start value <v> outside [<min>, <max>]` | change the bounds or the value in the netlist |
| E0295 | `no convergence after <n> iterations, cost <c>, best values written to report` | more iterations or a better start; the last part only with `-o` |
| E0296 | `'<file>' already exists, not overwritten` | file of `--write-params` |
| E0297 | `simulation failed at start values: <message>` | the netlist does not run |
| E0298 | `cannot write report '<file>'` | no such folder, or no permission; no partial file |
| E0300 | `measurement at <t> s, the simulation runs from 0 to <t> s` | longer `.tran`, or cut the measurement |
| E0301 | `measurement column '<c>' in <unit> does not fit probe '<p>' in <unit>` | another quantity |
| W0290 | `parameter '<inst>.<p>' not identifiable from the data` | see [above](#values-the-data-do-not-give) |
| W0291 | `the fit stopped before it converged: no smaller step lowers the cost` | the simulation is too rough: smaller steps in `.tran` |

Exit codes: 0 fit done (also with W0290 and W0291), 1 input or output error or no convergence, 2 invalid command line.
Errors of the measurement file: [library.md](library.md#driving-quantities).

## Limits

- Only parameters of parts in the netlist (`X` cards), also inside `.subckt`; not of parts inside of other parts, not
  R, L or C values, not features or drives.
- One start, no search for other minima.
