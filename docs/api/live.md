# Live results of many runs: `--live`

`lohuwika run --mc <n> --live <target>` shows a Monte Carlo analysis while it grows: one JSON line per
finished run and running statistics (LoHuWiKa#112). It also works with a netlist that has a `.step`
line. The runs, their values and the exit code stay as in [tolerance.md](tolerance.md) and
[step.md](step.md).

```sh
lohuwika run --mc 1000 --live stdout circuit.cir
lohuwika run --mc 1000 --live file:live.jsonl -o runs.csv circuit.cir
lohuwika run --mc 1000 --live tcp:127.0.0.1:9000 circuit.cir
```

| Target | Lines go to |
|---|---|
| `stdout` | standard output; the CSV is then written only with `-o` |
| `file:<path>` | the end of this file |
| `tcp:127.0.0.1:<port>`, `tcp:[::1]:<port>` | every reader that connects to this port. Port 0: a free one |

## Port

- LoHuWiKa opens the port and prints `notice: live port <port>` on standard error before the first run.
- The port is for programs on the same computer only. Every program there can read it.
- Any number of readers. The runs never wait for one, neither at the start nor later.
- A late reader gets the first line and up to 1023 of the lines before it.
- Up to 1024 lines wait for a slow reader, further ones are dropped for this reader only. At the end
  it keeps getting lines as long as it takes at least one every 0.1 s. Then:
  `notice: --live: reader <k> was too slow, <n> lines dropped`. A reader that closed its connection
  counts the same way.
- To get every line in any case, use `stdout` or `file:`.

## Lines

UTF-8, one JSON object per line. The order of the keys has no meaning. Readers skip kinds and keys
they do not know. A change that breaks readers raises `live_version`.

### `hello`

The first line: `{"kind":"hello","live_version":1}`.

### `mc_run`

One line per run, in the order the runs end.

```json
{"kind": "mc_run", "run": 7, "seed": 3, "values": {"r1": 1012.5, "c1": 1.6e-07},
 "meas": {"amp": 0.7074}, "checks": {"amp": "pass"}}
```

| Key | Content |
|---|---|
| `run` | number of the run from 1, as in the CSV |
| `seed` | seed of the analysis, up to 2^64 - 1. `--mc <run> --seed <seed>` gives this run again as its last one. `null` with `.step` |
| `values` | value of every toleranced element or stepped parameter |
| `meas` | value of every `.meas`; `null` when undefined |
| `checks` | `pass` or `fail` for every `.meas` with a `.check` |
| `error` | only for a run that failed: its code. `meas` is then empty and every check is `fail`, also when the run cannot be built (LoHuWiKa#268) |

### `mc_stats`

After the first run, then every 250 ms, and as the last line.

```json
{"kind": "mc_stats", "done": 120, "total": 1000,
 "meas": {"amp": {"min": 0.66, "max": 0.75, "mean": 0.708, "sigma": 0.023,
                  "hist": {"edges": [0.66, 0.6645], "counts": [5]}}},
 "yield": 0.55, "worst": [{"run": 46, "check": "amp", "margin": -0.79}]}
```

| Key | Content |
|---|---|
| `done`, `total` | finished runs, also failed ones, and all runs |
| `min`, `max`, `mean`, `sigma` | over the runs with a value; `sigma` is the sample σ, 0 for one run. `null` without a value |
| `hist` | 20 equal bins from `min` to `max`: 21 `edges`, 20 `counts` (the example is cut). Without a width everything is in the first bin |
| `yield` | part of the finished runs that pass every check, 0 to 1; `null` without a `.check` |
| `worst` | up to 10 checked values, the worst first. `margin`: distance to the next limit, below 0 outside, as a part of the allowed width (one limit: of its magnitude; 0: in the unit of the value). `null`: no value |

The numbers of the last line are the ones of the table of `--mc`.

## Errors

`file:<path>` with the netlist or the file of `-o` is a usage error
([rule](transient.md#files-that-are-never-replaced)).

| Code | Text | Exit code |
|---|---|---|
| E1410 | `error E1410: cannot open live port <p>: <reason>` | 1, nothing run |
| E1411 | `error E1411: --live tcp accepts only 127.0.0.1 or ::1` | 2 |
| E1412 | `error E1412: --live needs --mc or --step` (`--step`: a `.step` line in the netlist; also with `--wc`) | 2 |
| - | `lohuwika: error: option --live needs stdout, file:<path> or tcp:127.0.0.1:<port>` | 2 |
| - | `lohuwika: error: cannot write '<path>'` | 1 |
