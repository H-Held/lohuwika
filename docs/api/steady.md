# Steady state of `lohuwika run`

Tells when a circuit has settled and repeats its cycle, and how long the cycle is. The values of the
run do not change. Ticket: LoHuWiKa#018.

```sh
lohuwika run --steady "v(out)" buck.cir -o buck.csv
lohuwika run --steady auto --steady-stop buck.cir -o buck.csv
```

| Option | Meaning |
|---|---|
| `--steady <signal>` | Signal that gives the edges: `v(<net>)` or `i(<element>)` as in the CSV header |
| `--steady auto` | The node voltage with the most rising edges, chosen when one has `2 * cycles + 1` |
| `--steady-tol <rel>` | Largest relative change from cycle to cycle, above 0 (default 1e-3) |
| `--steady-abstol <x>` | Added to it, in V or A, 0 or more (default 1e-6) |
| `--steady-cycles <n>` | Cycles in a row within the tolerance, at least 2 (default 3) |
| `--steady-stop` | End the run when settled. All rows before are the same as without it |
| `--steady-extra-cycles <n>` | With `--steady-stop`: simulate n more cycles first (default 0) |

One line on standard error:

| Line | Meaning |
|---|---|
| `steady: settled at t=<s> s, period=<s> s, cycles=<n>` | End of the last cycle needed, length of that cycle, cycles until then |
| `steady: not settled, largest change <x> in <metric> over last period` | There is a cycle, but it still changes. The metric is the one furthest from its tolerance |
| `steady: no pattern` | Fewer than `2 * cycles + 1` rising edges, with W0320 |

With `--progress=json` the state of the detection is in every progress line
([PROGRESS_JSON.md](../integration/PROGRESS_JSON.md)).

## How it works

- A cycle starts where the signal rises through the middle between its minimum and maximum. An edge
  needs 5 % of the peak-to-peak value below and above that level. The level follows the last cycle,
  so the start of the run does not matter.
- Per cycle: minimum, maximum, mean and RMS value of every node voltage and current of the CSV, and
  the length of the cycle. Settled: each differs from the cycle before by at most
  `abstol + tol * |value|`, for the length `tol * length`.

## Limits

- **Settled is not the final value.** Only neighbouring cycles are compared. With a time constant
  `tau` much longer than the cycle `T`, a value is still about `change * tau / T` away from its end.
  Use a smaller `--steady-tol` then.
- **Take a clock or switching node for an exact period.** A slow output that still drifts moves its
  own edges: up to 0.6 % were seen on converter outputs with the default tolerance. The node of
  the gate or the switch gave the period exactly.
- `auto` starts to compare after its choice, so it needs a few cycles more than a named signal.
- Not with `.step`, `--mc`, `--wc`, `--cosim`, `--power` and `--reuse`. `--cache` is off.

## Codes

| Code | Text | Exit code |
|---|---|---|
| E0320 | `lohuwika: error E0320: steady: probe '<signal>' not found` | 1, nothing run |
| E0321 | `lohuwika: error E0321: steady: --steady-cycles must be at least 2` and the like | 2, nothing run |
| W0320 | `warning W0320: steady: no recurring pattern on '<signal>': <n> rising edges, <m> needed` | unchanged |

- **E0320 explained:** the signal is no column of the run. Use a name of the CSV header.
- **E0321 explained:** one cycle cannot be compared, and a tolerance of 0 is never reached.
- **W0320 explained:** a DC circuit, a run that is too short, or a signal without a cycle. Take
  another signal or a longer `.tran`.
