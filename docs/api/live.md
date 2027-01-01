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

`lohuwika live <board>` sends the results of a board that changes the same way:
[Live layout](#live-layout-lohuwika-live).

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

## Live layout: `lohuwika live`

`lohuwika live <board.kicad_pcb> --live <target>` watches a KiCad board. After every change it runs the
[layout checks](layout.md) again and, with a netlist, a Monte Carlo analysis with the values of the layout
(LoHuWiKa#113). It never writes to the board or next to it. Ctrl+C ends it with exit code 0, and so does a
reader that closes the standard output (seen at the next line).

```sh
lohuwika live board.kicad_pcb --live stdout
lohuwika live board.kicad_pcb --live tcp:127.0.0.1:9000 --checks decoupling,kelvin
lohuwika live board.kicad_pcb --live stdout --netlist supply.cir --mc 200 --seed 1
```

| Option | Meaning |
|---|---|
| `--live <target>` | needed; the [targets](#live-results-of-many-runs---live) and the [port](#port) from above |
| `--checks <list>` | `decoupling`, `crossings`, `kelvin`, `stray`. Default: `crossings` and those with entries in the config file |
| `--config <file>` | [config file](layout.md#config-file-lohuwika-layouttoml); default `lohuwika-layout.toml` next to the board |
| `--netlist <file>`, `--mc <n>` | only together: `n` runs of this netlist after the checks |
| `--seed`, `--jobs`, `--library` | as for [`run --mc`](tolerance.md). Every state has the same seed, so two states differ only by the layout |

### When it runs

- Once at the start, `board_rev` 0. Then after every change of the content; each one counts `board_rev` up.
- A change counts when the file stayed the same for 300 ms. A file saved again with the same content is no
  change. Quick saves count once, with the last content; on a busy computer also saves that are further apart. A file that stays half written for longer is E1420, and the next content is a new state.
- As soon as a new content is seen, the analysis of the state before is stopped. None of its lines follows,
  so a state that was replaced has no last `mc_stats`.
- The config file and the netlist are read at the start only. The part library is checked at the start and read again for
  every state of the board. A library that is gone then gives an `error` line, and the program goes on.
- Warnings about the netlist come once at the start, on standard error.

### Lines

The rules of the [lines](#lines) above apply. Every line, also `hello`, `mc_run` and `mc_stats`, has
`board_rev`. It never falls. A view that gets lines from several places ignores every line with a smaller
`board_rev` than the largest it has seen.

`layout`, one per check:

```json
{"kind": "layout", "board_rev": 4, "check": "decoupling",
 "summary": {"good": 39, "ok": 1, "bad": 0, "findings": 0},
 "changed": [{"name": "C5:U5", "key": "distance_mm", "before": 1.5, "after": 4.5, "trend": "worse"}],
 "findings": []}
```

| Key | Content |
|---|---|
| `summary` | totals of the tool and the number of `findings`. `kelvin`: `entries` and how many are `ok` |
| `changed` | values that differ from the last `layout` line of this check, by entry (`name`) and place in the result of the tool (`key`, such as `placement.area_mm2`). `null`: not there. `trend`, only for numbers: `better`, `worse`, `same` or `null` |
| `findings` | as in the JSON of the tool |

`params`, before the runs when the config has a `[[live.param]]`:

```json
{"kind": "params", "board_rev": 4,
 "params": [{"element": "rt", "source": "dc:J3.1:J4.1", "value": 0.0574}]}
```

`value` is in ohm or henry and is the nominal value of the element; its `.tol` stays. `null`: the layout has
no value, for example without a track. The runs then use the value of the netlist (`netlist_value`), and
`code` and `text` give the reason.

`error`: something of this state failed; the program goes on. `code`, `text`, for E1420 also `reason`, for a
failed check also `check`.

### Values of the layout

```toml
[[live.param]]                  # in the config file of the board
element = "RT"                  # resistor of the netlist
source = "dc:J3.1:J4.1"         # resistance of the copper between two pads

[[live.param]]
element = "LLOOP"               # inductor of the netlist
source = "loop:hot loop"        # inductance of this [[loop]]
```

Details: [layout.md](layout.md#config-file-lohuwika-layouttoml).

### Errors of `live`

| Code | Text | Exit code |
|---|---|---|
| E1420 | line `{"kind":"error","code":"E1420","text":"cannot read board after save"}` with `board_rev` and `reason`: not readable, also not in 3 more tries 100 ms apart, or no KiCad board | goes on |
| E1421 | `error E1421: unknown live check '<name>'` | 2 |
| E1422 | `error E1422: live param element '<el>' not in netlist` | 1 |
| E1423 | `error E1423: live param element '<el>' is no resistor with a plain value, as 'dc:<A>:<B>' needs` (`loop:<name>`: `inductor`) | 1 |
| E1424 | in `params`: `loop '<name>' is smaller than its track` or `'<source>' gives no value above 0` | goes on |

A board, config or netlist that cannot be used at the start ends the program with its usual message and exit
code. `file:<path>` with one of these files is a usage error.
