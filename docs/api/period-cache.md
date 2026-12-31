# Period cache of `lohuwika run`

Long runs of a circuit that repeats its cycle: only a share of the cycles is simulated, the others are
repeated from the last simulated one. **The result is approximate**, within the tolerances of
[`--steady`](steady.md). Without the option nothing changes. Ticket: LoHuWiKa#031.

```sh
lohuwika run --steady "v(gate)" --period-cache buck.cir -o buck.csv
lohuwika run --steady "v(c1)" --period-cache --cache-guard 0.1 astable.cir -o astable.csv
```

| Option | Meaning |
|---|---|
| `--period-cache` | Replay cycles after `--steady` tells that the circuit has settled |
| `--cache-q 1\|3\|10` | Replay when the circuit is within q tenths of the tolerance of its steady state (default 1). 10 starts earlier |
| `--cache-guard <x>` | Share of the cycles that is still simulated and checks the entry, above 0, at most 1 (default 0.05). 1: every cycle is simulated |

The tolerance is `abstol + tol * |largest value in the cycle|` with `--steady-tol` and `--steady-abstol`.

One line on standard error, after that of `--steady`:

```text
period cache: 18952 of 19971 settled periods replayed, 997 checked, 0 dropped
```

A circuit without a clock also gets `, estimated phase error <s> s (<x> % of a period)`.

The first line of the CSV is a comment. Periods count from the first rising edge of the signal:

```text
# cache: periods 50..19998 replayed, except 997 simulated in between
```

With `--progress=json` the counters are in `patterns.cache`
([PROGRESS_JSON.md](../integration/PROGRESS_JSON.md)).

## How it works

- After a whole number of cycles a settled circuit is in the same state. The solver keeps its state and
  only its time moves on. The simulated cycles together are one unbroken run, so errors do not add up.
- **With a clock** (a source whose period fits the cycle) the length of a cycle is exactly that of the
  source. **Without one** it is the mean of the simulated cycles, from edge to edge of the signal.
- A replayed cycle has fewer rows. A straight line between them is within a tenth of the tolerance of
  the rows left out. The smallest and largest value of every column stay.

## When nothing is replayed

A shortcut must not give a wrong result without a word. A cycle is replayed only when all of this holds:

- **Sources.** Every source repeats with the cycle until the end of the replayed time. A step of a
  `PWL` source, the end of a limited `PULSE` or a breakpoint is always simulated. After it the cache
  learns again.
- **State.** The last 11 starts of a cycle are equal within the limit of `--cache-q`: voltages,
  currents, switches and gate drivers.
- **Steady state.** The distance from the steady state is within that limit too. It follows from the
  change over the last 10 cycles and the state-transition matrix of one cycle, as in
  [shooting.md](shooting.md). Neighbouring cycles of a slow circuit look equal long before that.
- **Guard.** Each check compares the state, the smallest and largest values and that distance with the
  entry. More than the tolerance: the entry is dropped with W0370 and the cache learns again. After 5
  drops it goes off.

Else the run goes on without the cache, and W0371 or W0372 tells why. Its rows are then the same, bit
for bit, as without the option.

## Limits

- **A rare event inside of the circuit** that no source and no state announces cannot be seen. The
  simulated cycles are the only check.
- Only for the compiled solver. A circuit that needs the general one gives W0372. So does `method=gear`.
- The matrix costs about two cycles per capacitor and inductor. The cache stays off when that is more
  than half of the time left.
- `accepted`, `rejected` and the switch events of `--timing` count the simulated cycles only.
- A value from a signal with fast ringing keeps nearly all rows: the time for writing the CSV stays.
- Not with `--steady-stop`, `--shoot`, `--format bin` and `--fixed-step`.
- To simulate a single cycle of the steady state only: [shooting.md](shooting.md).

## Measured

Median of 5 runs on a shared machine, `--timing`, default options.

| Circuit | Full run | With the cache | Factor |
|---|---|---|---|
| PWM low-pass, 20 kHz, 1 s, `--record none` | 1.94 s | 0.18 s | 10.6 |
| The same with a CSV, whole command | 3.29 s | 0.62 s | 5.3 |
| Astable, 1 kHz, 30 s, `--record none` | 58.1 s | 5.6 s | 10.3 |

Accuracy against the full run, limit 1e-3 relative and 1e-6 absolute:

- PWM: 100 samples and the smallest and largest value of every cycle are within the limits.
- Astable, `--max-step 1u` for both runs, three circuits (another start, other values): all 600 values are within
  the limits after 3 s and after 30 s, the largest deviation is 0.09 of the limit.
- Astable, default step: **the replay is as exact as the solver, not more.** The solver places each edge with a
  scatter of up to 4.6 ns. On steep parts the full run then misses the limits against its own next cycle, in up
  to 3 of 600 values, by up to 2.9 times. The cached run misses them in up to 4 of 600, by up to 2.0 times.
  Use a smaller `--max-step` when single values at an edge matter.
- The phase is off by at most 84 ns (0.008 % of a period) after 30 s, with `--max-step 1u` by at most 9 ns.

The estimated phase error follows from the scatter of the simulated cycles only. When the cycle locks to the time
steps, the scatter is nearly zero and the estimate is too small: 0.4 ns told, 8.8 ns measured.

## Library

`Settings::period_cache` with `Settings::pattern`; the counters are in `SimResult::period_cache` and in
`Step::cache`.

## Codes

| Code | Text | Exit code |
|---|---|---|
| E0370 | `lohuwika: error E0370: --period-cache needs --steady <probe>` | 2, nothing run |
| E0371 | `lohuwika: error E0371: --cache-q must be 1, 3 or 10` | 2, nothing run |
| E0372 | `lohuwika: error E0372: --cache-guard must be in (0, 1]` | 2, nothing run |
| W0370 | `warning W0370: period cache: guard deviation <d> exceeds tolerance, entry dropped` | unchanged |
| W0371 | `warning W0371: period cache: no recurring pattern, running without cache` | unchanged |
| W0372 | `warning W0372: period cache: <reason>, running without cache` | unchanged |

- **E0370 explained:** the cycle comes from a signal. Name one with `--steady`, best the clock or the
  switching node.
- **E0371 explained:** other values are not tested.
- **E0372 explained:** without any check a wrong entry would stay unseen.
- **W0370 explained:** a simulated cycle differs from the entry by `<d>` tolerances. The cycles replayed
  since the check before may be off by up to that much. Use a larger `--cache-guard` or run without the
  cache.
- **W0371 explained:** `--steady` found no settled cycle. See W0320 there.
- **W0372 explained:** one of the conditions above does not hold. `going on without cache`: cycles were
  replayed before, the rest was simulated.
