# Parameter step: `.step`

LoHuWiKa#062. `lohuwika run` runs a netlist once per value of one to three global
parameters. Each step is a full run with its own operating point.

```spice
.param R=1k
.param C=1u
R1 in out {R}
C1 out 0 {C}
.step param R 1k 3k 1k
.tran 10u 5m
.meas tran tau trig v(in) val=0.5 rise=1 targ v(out) val=0.632 rise=1
```

## Syntax

| Line | Values |
|---|---|
| `.step param <name> <start> <stop> <incr>` | `start`, `start + incr`, ... up to `stop` (also downwards with a negative `incr`) |
| `.step param <name> list <v1> <v2> ...` | the values given |
| `.step dec param <name> <start> <stop> <points>` | `points` values per decade from `start` up to `stop`, `0 < start <= stop` |
| `.step oct param <name> <start> <stop> <points>` | the same per octave |

- `<name>` must be a global `.param` of the netlist. Every `.param` computed from it follows
  the step (`.param g={2*R}`).
- Up to 3 `.step` lines; the runs are all combinations. The first line is the outer loop,
  the last line changes fastest.
- At most 10 000 runs.
- `.step` only in the netlist file itself, not in an include file.

## Output

CSV (`-o <file>` or standard output): first column `step` (from 1), one column per stepped
parameter (lower case, as all names), then the columns of the run. The rows of all steps
follow each other in step order:

```text
step,r,time,v(in),v(out),i(v1)
1,1000,0,0,0,0
...
2,2000,0,0,0,0
```

A step that fails (no convergence, step limit, a value the circuit refuses) gives the line
`step <i>: error <code>` instead of its rows; the other steps run on, exit 1 at the end.

Standard error: one progress line per step, `step <i>/<n>: <name>=<value> ...`, then the
warnings of that step. Measurements: one table for all steps, first column `step`:

```text
step | name | value       | unit | min | max | result
1    | tau  | 0.000999673 | s    | -   | -   | -
```

A `.check` that fails in any step gives `error E1001: <n> of <m> checks failed` (all step
checks counted), exit 3.

## Several steps at once: `--jobs`

`--jobs <n>` runs `n` steps (or tolerance runs, [tolerance.md](tolerance.md)) at the same time, each on one core (solver and CSV writer).
Default: the cores the process may use. The output is byte for byte the same for every
`n`, in step order. With `--jobs 1` a step uses `--threads` like a single run. Without
`.step`, `--jobs` does nothing.

Not with `.step`: `--cosim`, `--power`, `--reuse`, `--cache`, `--digits`, `--op-out`,
`--report`, `--thin`, `--timing` (exit 2, `lohuwika: error: <option> cannot be used with
.step`). A project file with `cache = true` is ignored for steps.

## Errors

| Code | Text | Exit |
|---|---|---|
| E1050 | `<file>:<line>: error E1050: .step gives <n> runs, limit 10000`; `<n>` is `more than 10^30` when it is that large (also for one line) | 1, nothing run |
| E1051 | `<file>:<line>: error E1051: .step: unknown parameter '<name>'` | 1, nothing run |
| E1052 | `lohuwika: error E1052: --jobs needs 1 or more` | 2 |
| E1053 | `<file>:<line>: error E1053: .step: <reason>` (syntax, more than 3 lines, a parameter twice); in a step: `.step needs a .tran analysis` | 1 |
| E1053 | `<file>:<line>: error E1053: .step: only in the netlist file, not in an include`, when the netlist file has a `.step` too; nothing runs | 1 |
| - | `<file>:<line>: error: .step: only in the netlist file, not in an include` (netlist file without `.step`: message of the single run) | 1 |
| - | `lohuwika: error: step <i>: cannot write its rows` (that step failed) | 1 |
