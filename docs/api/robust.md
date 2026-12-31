# Robustness test (`lohuwika robust`)

Which single part failure breaks the circuit? `lohuwika robust` changes one part
at a time (open, short, value drift), runs the `.tran` and all `.meas` and
`.check` lines of the netlist per variant, and reports which faults make which
checks fail. Ticket: LoHuWiKa#100. Checks: [measurements.md](measurements.md).

```text
lohuwika robust <netlist> [--faults open,short,drift] [--drift <percent>]
                        [--parts <list>] [--json <file>] [--threads <n>]
```

**Analysis:** only `.tran`. A netlist with `.ac` or `.dc`, or with `.op` alone, stops with E1316 before the
first run. Without any analysis the message is that of `lohuwika run`: `no .tran directive`.

**No `.step`:** every run here would see only the value of the `.param` line, so a netlist with `.step` is an error
(LoHuWiKa#324). Take the line out and set the value to test in `.param`. Checks over all steps:
[`lohuwika run`](step.md).

| Option | Meaning | Default |
|---|---|---|
| `--faults <list>` | comma list of `open`, `short`, `drift` | `open,short` |
| `--drift <percent>` | drift of the value, `> 0` and `< 100` | `20` |
| `--parts <list>` | comma list of part names (case ignored) | all parts except independent V and I sources |
| `--json <file>` | also write the result as JSON (below) | none |
| `--threads <n>` | variants run in parallel on `n` threads | all cores |

## Example

```spice
* 10 V divider
V1 in 0 10
R1 in out 10k
R2 out 0 10k
.tran 1u 10u
.meas tran vout avg v(out)
.check vout min=4.5 max=5.5
.end
```

```text
$ lohuwika robust divider.cir
part | fault    | result
-    | baseline | pass
R1   | open     | breaks: vout
R1   | short    | breaks: vout
R2   | open     | breaks: vout
R2   | short    | breaks: vout

part | faults | breaking
R1   | 2      | 2
R2   | 2      | 2
robust: 4 faults, 4 break at least one check
```

## Fault models

| Fault | Two-pin part | Multi-pin part (Q, M, S, E, G) |
|---|---|---|
| `open` | part replaced by 1 TΩ between its pins | one fault per pin (`pin <n>`): the pin moves to a new net, joined to its old net by 1 TΩ |
| `short` | part replaced by 1 mΩ between its pins | one fault per pin pair on different nets (`pins <a>-<b>`): 1 mΩ added between the two pins |
| `drift` | value × (1 + d) (`+<d>%`), then value × (1 − d) (`-<d>%`) | none |

- An inductor in a `K` line, or coupled by `coupling=on` of a [board](pcb-coils.md#coupling-of-the-coils-coupling), stays with its coupling:
  `open` puts 1 TΩ in series, `short` 1 mΩ between its ends. So the other windings see the short (LoHuWiKa#404).
- 1 TΩ and 1 mΩ instead of a true open or short: no net loses its DC path and
  no voltage loop appears, so the matrix stays regular.
- Pins count from 1 in netlist order. A MOSFET has the pins drain, gate and
  source; the bulk stays on the source net (the importer needs it there).
- `drift` applies to R, L, C and independent V and I sources: the DC value,
  `pulse` `v1 v2`, `sin` `vo va` and every `pwl` value. Interference functions
  ([interference.md](../parts/interference.md)): only the level, `mains` `rms`,
  `eft`/`surge`/`esd`/`rfam` `level`, `wifi` `amp`, `telegraph` `low` and
  `high`; a level left out gets its default scaled (`mains` 230 V, `wifi` 1,
  `telegraph` `high` 1). Frequencies, times, seeds, harmonics and dips stay.
- The label shows the percentage as given: `--drift 7` gives `+7%` and `-7%`.
- A replaced part keeps its name: `i(<part>)` in a `.meas` then is the current
  of the replacing resistor.
- Default parts: every element with at least two pins except independent `V`
  and `I` sources. These are the test bench (supply, stimulus); name them with
  `--parts` to test them too.
- Only single faults. Several faults at once and Monte Carlo are out of scope.

## Order and output

1. Baseline run (no fault) first. A failing baseline stops with E1311.
2. Variants in a fixed order, independent of `--threads`: parts in netlist
   order; per part `open`, `short`, `drift`; pins and pin pairs in netlist
   order; drift up before down.

Standard output:

1. Table `part | fault | result`, first row the baseline. `result`: `pass`,
   `breaks: <check>, ...` (failed checks in netlist order), or
   `breaks: no convergence (<code>: <message>)`.
2. Criticality per part (netlist order): `part | faults | breaking`.
3. Last line `robust: <n> faults, <k> break at least one check`.

A variant whose import or simulation fails counts as
`breaks: no convergence` with its error code (E1013 for a failed simulation,
the import code otherwise, as in [report.md](report.md)); the run continues.

Standard error: each [warning of the engine](transient.md#warnings) as
`<run>: warning: <text>`, in the order of the table; also for a run that fails later.
`<run>` is `base` for the baseline, else part and fault as in the table:

```text
base: warning: Operating point not found; transient starts from 0 V.
R1 open: warning: Operating point not found; transient starts from 0 V.
```

## Exit codes

| Code | Meaning |
|---|---|
| 0 | report written, also when faults break checks |
| 1 | netlist error, no `.tran` (E1316), `.step`, no `.check` (E1310), baseline fails (E1311), baseline simulation fails, JSON file not writable |
| 2 | invalid command line (E1312 to E1315 and usage errors) |

## Errors

| Code | Text | Exit |
|---|---|---|
| E1310 | `<netlist>: error E1310: robust needs at least one .check in the netlist` | 1 |
| E1311 | `<netlist>: error E1311: baseline run fails check '<name>'; fix it before the robustness test` | 1 |
| E1312 | `lohuwika: error E1312: unknown part '<ref>'` | 2 |
| E1313 | `lohuwika: error E1313: --drift must be > 0 and < 100` | 2 |
| E1314 | `lohuwika: error E1314: --threads must be a whole number of at least 1` | 2 |
| E1315 | `lohuwika: error E1315: unknown fault '<name>'; known: open, short, drift` | 2 |
| E1316 | `<netlist>: error E1316: robust needs a .tran analysis in the netlist` | 1 |

`.step` in the netlist: `<netlist>: error: robust cannot be used with .step`, exit 1. A `.step` line that `lohuwika run`
refuses gives the text of `lohuwika run` (E1053).

Baseline simulation failure: `<netlist>: error E1013: baseline run: simulation
failed: <message>`, exit 1. E1317 to E1319 are free for later robustness
errors.

## JSON (`--json <file>`)

Schema: [robust.schema.json](robust.schema.json). No times in the file, so
the same netlist gives the same bytes with any `--threads`. Object keys are
written in alphabetical order; the example shows them in reading order.

```json
{
  "robust_version": "1.0",
  "lohuwika": "0.1.0-dev",
  "netlist": "divider.cir",
  "faults": ["open", "short"],
  "drift_percent": 20.0,
  "baseline": { "measurements": [{ "name": "vout", "value": 4.999999999749995, "result": "PASS" }] },
  "variants": [
    {
      "part": "R1",
      "fault": "open",
      "detail": "",
      "result": "breaks",
      "failed_checks": ["vout"],
      "error": null,
      "measurements": [{ "name": "vout", "value": 9.999999899000008e-08, "result": "FAIL" }]
    }
  ],
  "parts": [{ "part": "R1", "faults": 2, "breaking": 2 }],
  "summary": { "faults": 4, "breaking": 4 }
}
```

| Field | Meaning |
|---|---|
| `faults` | fault kinds of the run, in the order open, short, drift |
| `variants[].detail` | empty, `pin <n>`, `pins <a>-<b>`, `+<d>%` or `-<d>%` |
| `variants[].result` | `pass` or `breaks` |
| `variants[].error` | `null`, or `{code, message}` of a variant that did not converge (then `measurements` is empty) |
| `measurements[].value` | `null` when undefined |
| `measurements[].result` | `PASS`, `FAIL` or `-` (no `.check`) |

See also: [CLI usage](../../README.md), [changelog](../../CHANGELOG.md).
