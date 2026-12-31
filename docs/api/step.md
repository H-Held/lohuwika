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
`--report`, `--thin`, `--ac-format`, `--noise-detail`, `--strict` (exit 2, `lohuwika: error: <option> cannot be used with
.step`). [`lohuwika test`](test.md#errors) refuses a netlist with `.step`: status `error`,
exit 1. A project file with `cache = true` is ignored for steps.

`--record on-fail` keeps only the rows of steps with a failed check
([table-file.md](table-file.md#only-failed-runs)).

### Import and plan

Steps that change only values of R, C and L share one import per job and one plan of the solver
(LoHuWiKa#198). A step that changes anything else, for example a model, a source or the number of
elements, is imported again; the plan is made again when the equations have another form or another
pivot order. The output does not depend on it.

### RAM budget

LoHuWiKa#199. A step starts only when the budget of `--max-ram`
([transient.md](transient.md#ram-budget---max-ram)) has room for its result; else it waits. A
result leaves the RAM as soon as its rows are written, in step order. Expected size: the largest
result so far. With `--max-ram` the first step runs alone and gives it; with `auto` the first step
estimates it after 5 % of its time. `--record on-fail` and `pre-post`: the rows a run holds until its
checks are known count too, also when it passes (LoHuWiKa#267). One result larger than `--max-ram`: one step at a time, rows
above the budget go to the temporary file, `notice: --jobs 1 because of --max-ram`.

The budget covers the results. The program and the text on its way to the output need more: about
10 MiB for a small netlist on 8 cores. With several jobs on Linux (glibc), the memory of a written
result above 1 MiB goes back to the system at once (LoHuWiKa#305).

## One file per run: `-o <dir>/`

LoHuWiKa#199. `-o` with a `/` at the end (Windows also `\`) and `.step`, `--mc` or `--wc`:
`<dir>/<run>.csv` (`--format bin`: `<run>.bin`), numbered from 1, each as the file of a single
run, without the columns of the step. The folder is made if it is missing; other files in it stay.
The values of the runs are on standard error, `--mc` and `--wc` too: `run <i>/<n>: <element>=<value>`.
A failed run: the CSV has only its line `step <i>: error <code>`, a binary file is not written and
an old one is removed.

The files are written while other runs go on. Ctrl+C leaves the rows written so far.

## Phase times: `--timing`

One JSON line per run, then one with the sum ([timing.md](timing.md#several-runs)).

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
| - | `lohuwika: error: cannot write '<dir>/'`: a file has that name, or no permission | 1, nothing run |
| - | `lohuwika: error: cannot write '<file>'`: no further run starts | 1 |
