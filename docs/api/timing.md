# Phase times: `lohuwika run --timing`

One JSON line on standard error after the run. The CSV does not change. Times in seconds.

| Key | Meaning |
|---|---|
| `timing` | format version, `1` |
| `read_s` | netlist and include files, disk to memory |
| `parse_s` | lexer, flattening, import into a circuit |
| `plan_s` | turning the netlist into machine code |
| `solve_s` | operating point and time loop; in a co-simulation without the two parts below |
| `exchange_s` | co-simulation (LoHuWiKa#364): messages, input events and bookkeeping between the solver and the endpoints, else 0 |
| `emulator_s` | co-simulation: waiting for the endpoints, else 0 |
| `output_s` | formatting and writing the output |
| `compute_s` | `parse_s + plan_s + solve_s`: netlist in memory to last value handed to the writer |
| `total_s` | whole command in the process |
| `peak_rss_bytes` | peak resident memory (Windows: peak working set), `null` if unknown |
| `solver` | `machine code`, `table` (no machine code for this system), or the backend of the general solver |
| `fallback` | why the general solver did the run, else `null` |
| `interpreted` | why a formula ran in the interpreter of the compiled solver, else `null`, see [Formulas](#formulas) |
| `unknowns`, `samples`, `accepted`, `rejected`, `newton_iterations` | counters of the run |
| `threads` | cores the solver really used (LoHuWiKa#008), see [Cores of one run](#cores-of-one-run) |
| `ram_budget` | `max-ram` (given by `--max-ram` or the project file) or `auto` (LoHuWiKa#194) |
| `ram_budget_bytes` | RAM budget of the results at the end of the command, `null` if unknown ([transient.md](transient.md#ram-budget---max-ram)) |
| `ram_free_bytes` | free RAM at the end of the command: smallest of machine, cgroup, job object; `null` if unknown |
| `spilled_bytes` | bytes of packed rows the run put into the temporary file; `0`: all in RAM |

A co-simulation that stops early has 0 in `solve_s`, `exchange_s` and `emulator_s`.
Benchmark of long runs with this split: [scripts/bench/long](../../scripts/bench/long/README.md).

## Several runs

LoHuWiKa#199. With `.step`, `--mc`, `--wc`: one line per run in run order, with the key `run`
(from 1), then one line with the key `runs` (their number) for the sum. A single run has neither
key.

- Line of a run: its own times and counters. `total_s` is the time of its own work, without
  waiting. `read_s` is 0: the netlist is read once.
- Sum: phase times and counters added up, `unknowns` and `threads` the largest of any run,
  `solver` of the first run, `fallback` the first one. With `--jobs` the added times can be larger
  than `total_s`, the time of all runs together.
- `peak_rss_bytes`, `ram_budget_bytes` and `ram_free_bytes` are of the process at the end, the
  same in every line.

Values of `fallback` (LoHuWiKa#162, #163):

| Value | Cause |
|---|---|
| `invalid settings` | settings: zero step or tolerance |
| `fixed step`, `integration method` | fast mode with fixed steps or `method=gear`: only through the Rust API. Without fast mode both run on the compiled solver (LoHuWiKa#364) |
| `pin drivers` | co-simulation pins |
| `Newton iteration failed` | the compiled run gave up; the general solver runs the whole circuit again |
| `driven source` | load drivers of co-simulation |
| `settling switch` | library `switch` or `comparator`, and only the general solver found the operating point |
| `coupled saturating inductor` | only through the Rust API of `lohuwika-core` |
| `structurally singular matrix` | no pivot order holds for all step sizes, e.g. a current source into a capacitor with series resistance |
| `empty circuit`, `charge without junction`, `current probe without branch`, `program too large` | rare circuits |
| `step doubling`, `solver option`, `step log`, `no extrapolated start` | only through the Rust API |

## Formulas

LoHuWiKa#192. The compiled solver runs the formulas of B sources and library parts in its own
loops: formulas with the same code at once, value and derivatives with the operations of the
interpreter in the same order. The CSV is bit for bit the one of the interpreter. Values of
`interpreted`, the first formula left to the interpreter:

| Value | Cause |
|---|---|
| `curve in a formula` | the formula reads a curve of a part file |
| `formula with more than 8 controls` | more than 8 voltages, currents and `time`: no exact derivatives, differences |
| `formula from a closure` | sources of the Rust API without a tape, transfer functions (`laplace`) |
| `LOHUWIKA_FORMULAS=interpreter` | environment variable for tests and measurements: every formula in the interpreter |

Only that formula runs in the interpreter; the run stays on the compiled solver. On the general
solver `interpreted` is `null`. API: `Circuit::behavioural_current_tape` and
`behavioural_voltage_tape` take a `lohuwika_core::expr::Tape`; the closure API
(`behavioural_current_grad`, `behavioural_voltage`) stays and runs in the interpreter.

## Cores of one run

LoHuWiKa#008. `lohuwika run --threads <n|auto>`, or `threads` in section
`[simulation]` of `<netlist stem>.lohuwika.toml` (option wins over the file,
the file over `auto`). API: `Settings::threads`, `0` is `auto`. The number is
an upper limit. Only the compiled solver (`solver` `machine code`) shares a run;
the output is bit for bit the same for every count.

One core, with no other thread, when:

- the work of one Newton iteration is below `N_PAR` = 4000 (unit: about one
  machine instruction of the solver program, plus 40 per junction, MOSFET and
  charge). Measured 2026-12-18 on the 25 long suite50 circuits, i7-9850H with
  6 cores: of the 7 below, 3 lost with every core count (down to 0.58 times),
  4 gained at most 1.28 times;
- fewer than 2 independent blocks: the matrix is one chain and the devices do
  not split (LED strands, saturating inductors, early switches);
- `auto` only: fewer than 1000 time steps at the largest step (`tstop / tmax`,
  without tmax `tstop / min(tstep, tstop / 50)`): planning the cores and the trial
  below cost more than such a run gains (LoHuWiKa#193; `opamp_s3`: 0.89 times
  at 200 steps, 1.05 at 1000). Fast mode has 50 such steps: one core with `auto`;
- `auto` only: the first 1200 Newton iterations alternate in blocks of 200
  between all cores and one core; the run goes on with the faster one (team
  must be 3 % faster). With a number given, the cores always run.

More blocks than cores: as many cores as the limit; fewer: as many as blocks.
`auto` takes at most 4 cores, 6 from a work of 20000. Gains on the long suite50
circuits with `auto`: see `tickets/archive/008-threads-in-one-run/PROGRESS.md`.

