# Progress of a run: `lohuwika run --progress=json`

One JSON object per line on standard error while the simulation runs. The result does not change, not in
one bit. For programs that show a running simulation, such as lohuwika-studio. Ticket: LoHuWiKa#019.

```sh
lohuwika run --progress=json --steady "v(out)" buck.cir -o buck.csv 2> progress.jsonl
```

| Option | Meaning |
|---|---|
| `--progress=json`, `--progress json` | Write the lines |
| `--progress=none` | Write nothing (default) |
| `--progress-interval <seconds>` | Wall time between two `progress` lines, above 0 (default 0.5) |

## Lines

| `event` | When |
|---|---|
| `start` | Once, first: the netlist is read. Also when reading it failed; `nodes`, `elements` and `t_stop` are then `null` |
| `progress` | After a time step, when the interval is over |
| `done` | Once, last, after every message. A wrong command line writes no line at all. An option that does not fit the netlist, for example `--fft-out` without `.fft`, is found later: `start` and `done` with `exit_code` 2 |

```json
{"schema":1,"event":"start","version":"0.1.0-dev","wall_s":0.0004,"t":0.0,"t_stop":0.002,"fraction":0.0,"steps":0,"rejected":0,"newton_iters":0,"eta_s":null,"eta_quality":null,"nodes":6,"elements":10,"patterns":{"enabled":true,"probe":"v(out)","status":"searching","period_s":null,"settled_at_s":null,"edges_seen":0,"cycles_compared":0,"cache":{"enabled":false,"hits":0,"misses":0,"recomputed":0,"dropped":0}}}
{"schema":1,"event":"done","status":"ok","exit_code":0,"code":null,"message":null,"wall_s":0.17,"t":0.002,"t_stop":0.002,"fraction":1.0,"steps":63051,"rejected":6196,"newton_iters":157652,"eta_s":null,"eta_quality":null,"patterns":{"enabled":true,"probe":"v(out)","status":"settled","period_s":1e-05,"settled_at_s":0.0011,"edges_seen":80,"cycles_compared":78,"cache":{"enabled":false,"hits":0,"misses":0,"recomputed":0,"dropped":0}}}
```

- **Other text on standard error.** Warnings, measurement tables and the line of `--timing` go there too.
  A progress line is a line that is a JSON object with the key `event`.
- **Read standard error all the time.** The run waits when the pipe is full, as for every message. A
  closed pipe does not matter: the run goes on without the lines.

## Fields

Every line has all fields without a remark. The order of the keys has no meaning.

| Field | Type | Unit | Meaning |
|---|---|---|---|
| `schema` | integer | | version of the lines, `1` |
| `event` | string | | `start`, `progress` or `done` |
| `wall_s` | number | s | wall time since the start of the command |
| `t` | number or null | s | simulated time reached; `null` without a transient run (`.op`, `.dc`) |
| `t_stop` | number or null | s | end of the simulated time |
| `fraction` | number or null | | `t / t_stop`, 0 to 1. Below 1 at the end with `--steady-stop` or an error |
| `steps` | integer | | accepted time steps |
| `rejected` | integer | | rejected time steps |
| `newton_iters` | integer | | Newton iterations, with those of the operating point |
| `eta_s` | number or null | s | estimated remaining wall time `wall_s * (1 - fraction) / fraction`; a number only in `progress` lines from `fraction` 0.01 and `wall_s` 1 on |
| `eta_quality` | string or null | | `rough` below `fraction` 0.2, then `good`; `null` with `eta_s` |
| `patterns` | object | | state of `--steady` ([steady.md](../api/steady.md)) |
| `patterns.enabled` | boolean | | `--steady` was given |
| `patterns.probe` | string or null | | watched signal; with `auto` `null` until one is chosen |
| `patterns.status` | string | | see [below](#status-of-the-pattern) |
| `patterns.period_s` | number or null | s | length of the last cycle |
| `patterns.settled_at_s` | number or null | s | simulated time at which the circuit had settled |
| `patterns.edges_seen` | integer | | rising edges of the signal; stops when settled |
| `patterns.cycles_compared` | integer | | cycles compared with the one before |
| `patterns.cache` | object | | `--period-cache` ([period-cache.md](../api/period-cache.md)), counted in periods after the circuit has settled. Without the option `enabled` is `false` and the numbers are 0 |
| `patterns.cache.enabled` | boolean | | `--period-cache` was given |
| `patterns.cache.hits` | integer | | periods with a valid entry, replayed or computed again |
| `patterns.cache.misses` | integer | | periods simulated without a valid entry |
| `patterns.cache.recomputed` | integer | | hits computed again as a check |
| `patterns.cache.dropped` | integer | | entries removed after such a check |
| `version` | string | | only `start`: version of LoHuWiKa |
| `nodes` | integer or null | | only `start`: nodes without ground, with those inside of subcircuits and parts |
| `elements` | integer or null | | only `start`: devices, with those inside of subcircuits and parts |
| `status` | string | | only `done`: `ok`, or `error` with exit code 1 or 2 |
| `exit_code` | integer | | only `done`: exit code of the command. 3 (a failed `.check` or an exceeded limit) has `status` `ok`: the run is complete |
| `code` | string or null | | only `done`: code of the first error as in `--report json`; `null` with exit code 0 |
| `message` | string or null | | only `done`: its text |

`wall_s`, `t`, `steps`, `rejected` and `newton_iters` never get smaller from line to line.

### Field only with `--period-cache`

| Field | Type | Unit | Meaning |
|---|---|---|---|
| `patterns.cache.skipped_periods` | integer | | periods that were not simulated: `hits - recomputed` |

### Status of the pattern

| `patterns.status` | Meaning |
|---|---|
| `off` | no `--steady` |
| `searching` | not enough edges yet |
| `not_settled` | there is a cycle, but it still changes |
| `settled` | the cycle repeats |
| `no_pattern` | only at the end: not enough edges in the whole run |

## Stability

- `schema` stays 1 while fields are only added. Readers skip fields, events and values they do not know.
- A removed field or a changed meaning raises `schema`.

## Limits

- The estimate assumes that every part of the simulated time takes as long as the part before. Measured
  on 25 long circuits, for 80 % of them: 0.29 to 4.8 times the real time at `fraction` 0.01, 0.88 to 1.16
  times at 0.2.
- Lines come after accepted steps only: none during a long search for the operating point.
- When a run starts again (next fast level, general solver), `t` waits until the new attempt gets further.
  The counters contain the steps of all attempts, `--timing` only those of the last one.
- `--cosim` and `--power` write `start` and `done` only. So does a stored result (`--cache`, `--reuse`);
  its counters are those of the stored run.
- After an error `patterns` is as in the line before.
- Not with `.step`, `--mc` and `--wc`: use [`--live`](../api/live.md).

## Codes

| Code | Text | Exit code |
|---|---|---|
| E0340 | `lohuwika: error E0340: --progress: unknown mode '<m>' (use none or json)` | 2, nothing run |
| E0341 | `lohuwika: error E0341: --progress-interval must be > 0` | 2, nothing run |

- **E0340 explained:** `run` knows only these two modes. `text` belongs to `lohuwika route`.
- **E0341 explained:** the interval is a wall time in seconds, for example `0.1` or `100m`.
