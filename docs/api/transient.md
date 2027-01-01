# Transient run (`lohuwika run`)

Options of `lohuwika run` for the transient solver. Measurements:
[measurements.md](measurements.md); operating point:
[operating-point.md](operating-point.md); run report: [report.md](report.md);
parameter step `.step`: [step.md](step.md); tolerances `--mc`, `--wc`:
[tolerance.md](tolerance.md); start in the periodic steady state `--shoot`:
[shooting.md](shooting.md).

## Largest step (`--max-step`) and fast mode (`--fast`)

Ticket: LoHuWiKa#164. `--max-step <seconds>` sets the largest step by hand (units as in
the netlist, `2u`); it wins over the `.tran` tmax. Without it the largest step is tmax,
else `min(tstep, (tstop - tstart) / 50)`. `--fast[=1|2|3]` trades accuracy for time:
[fast-mode.md](fast-mode.md).

## Options that need `.tran`

`--fast`, `--max-step`, `--max-steps`, `--format bin` and `--thin` have no effect on `.op`, `.dc`, `.ac`, `.noise`, `.pz` and
`.loop`. With such a netlist each of them is a usage error (LoHuWiKa#323):

| Case | Message | Exit |
|---|---|---|
| first of these options, no `.tran` | `lohuwika: error: <option> needs a .tran analysis` | 2 |
| `--format bin` or `--thin` with `.dc`, `.ac`, `.noise`, `.pz` or `.loop` | `lohuwika: error: <option> cannot be used with <analysis>`, for `.loop` its `.ac` line | 2 |
| `--reuse` | `lohuwika: error: --reuse needs a .tran analysis and excludes --cosim and --power` | 1 |

`--cache` only gives the notice `cache: off without .tran`. `--fixed-step` stays allowed: it also changes the
Newton iteration of the operating point. `.options fast` in the netlist has no effect there and is no error.

## Step limit (`--max-steps`)

Ticket: LoHuWiKa#118. A run stops after a number of step attempts (accepted and
rejected steps). Default: the larger of 3 000 000 and
`100 * tstop / maximum step` (maximum step: `tmax` of `.tran`, else
`min(tstep, (tstop - tstart) / 50)`). The default grows with the run length:
40 kHz switching for 8 s at `.tran 100n 8` gets 8 000 000 000.

```text
$ lohuwika run --max-steps 1000 r2_step_limit.cir
r2_step_limit.cir: error: simulation failed: maximum step count 1000 exceeded at t = 1.234500e-5 s; raise it with --max-steps
```

- `--max-steps <n>`: `n` whole number >= 1. Applies to adaptive and
  `--fixed-step` runs.
- Default saturates at `u64::MAX`; no overflow for huge `tstop / tmax`.

| Case | Message | Exit | Report code |
|---|---|---|---|
| Limit reached | `<netlist>: error: simulation failed: maximum step count <n> exceeded at t = <time> s; raise it with --max-steps` | 1 | E1013 |
| `--max-steps 0`, not a number | `lohuwika: error: --max-steps must be a whole number > 0, got '<v>'` | 2 | - |
| `--max-steps` without value | `lohuwika: error: option --max-steps needs a value` | 2 | - |

`<time>`: simulation time of the last accepted step, 7 significant digits.

## RAM budget (`--max-ram`)

LoHuWiKa#194. Rows of the result stay in RAM while they fit the budget; then blocks of about
1 MiB go packed to a temporary file ([table-file.md](table-file.md#memory-during-the-run)).
Output byte for byte the same with any budget.

- `--max-ram <size>`: bytes, or with `K`, `M`, `G`, `T` (either case) times 1024, 1024^2,
  1024^3, 1024^4; decimal point allowed (`1.5G`). At least 1 byte. Budget below one block:
  every block but the current one leaves the RAM, no error.
- `auto` (default): 60 % of the free room plus the results already in RAM. Free room: the
  smallest of `MemAvailable`, every cgroup v2 limit of the process (Linux), and the memory
  limits of the job object of the process (Windows: process and job limit minus committed
  bytes). Asked every 64 blocks.
- Project file: `max_ram = "8G"`, `"auto"` or a whole number of bytes in `[simulation]`
  ([cache.md](cache.md)). `--max-ram` wins, also `--max-ram auto`.
- One budget per process: with `.step`, `--mc`, `--wc` and `--jobs` all runs together. A run waits
  until its result fits ([step.md](step.md#ram-budget)).
- `--timing` shows `ram_budget_bytes`, `ram_free_bytes` and `spilled_bytes`
  ([timing.md](timing.md)).
- Only the unpacked rows count. Measurements (`.meas`) and library parts still copy the
  whole result into RAM after the run.
- API: `Settings::max_ram` (`None`: auto), `table::ram_budget`, `table::results_in_ram`.

Why 60 %: measured, see `tickets/archive/194-max-ram-budget/SUMMARY.md`.

| Case | Message | Exit |
|---|---|---|
| E1070: `--max-ram 0`, `-1`, `8X`, no value | `lohuwika: error E1070: --max-ram needs a size like 512M or 8G, or auto` | 2 |
| `max_ram` in the project file invalid | `lohuwika: error: <file>:<line>: max_ram needs a size like 512M or 8G, or auto` | 2 |

E1070 explained: the value is not a size. Give a positive number of bytes, optionally with
`K`, `M`, `G` or `T`, or `auto`.

## Output file (`-o`)

LoHuWiKa#175. `run -o <file>` writes the file in place, after the simulation, as
before LoHuWiKa#161: an existing file keeps mode, owner, group and hard links
(Windows: attributes and ACL); a symbolic link is followed. No part file next
to it, also not after Ctrl+C.

| Case | `<file>` afterwards |
|---|---|
| simulation fails (for example the step limit), or Ctrl+C before writing | old content unchanged |
| writing fails (disk full, Ctrl+C while writing) | as far as written (state of Base) |
| file read-only, or folder read-only and no `<file>` yet | unchanged (missing); exit 1, `lohuwika: error: cannot write '<file>'` |
| folder read-only, `<file>` writable | written in place (no new file needed) |

### Files that are never replaced

An output that is an input, or that another output of the same call writes too, is a usage error: exit
code 2, before anything is written (LoHuWiKa#271).

| Text after `lohuwika: error: ` | Example |
|---|---|
| `-o: 'x.cir' is the netlist` | `run x.cir -o x.cir` |
| `--live: 'x.inc' is a file the netlist includes` | `run x.cir --mc 9 --live file:x.inc` |
| `--live and -o write the same file 'x.csv'` | `run x.cir --mc 9 --live file:x.csv -o x.csv` |
| `-o: 'runs/2.csv' is a file the netlist includes` | `run x.cir --mc 9 -o runs/` |
| `-o: 'b.kicad_pcb' is the board of the netlist` | `run x.cir -o b.kicad_pcb` with `.board "b.kicad_pcb"`; also its config |
| `-o: 'm.csv' is a file of a '.stim' line` | `run x.cir -o m.csv` with `.stim X1 x pwl file=m.csv` |

- **Outputs of `run`:** `-o`, `--live file:`, `--op-out`, `--fft-out` with the files of the further
  spectra (`.fft` lines in included files count), `--events`, `--report`; with `-o <dir>/` the files
  `<dir>/<run>.csv` or `.bin`, whatever the number of runs. Files of an earlier run are written again.
- **Inputs of `run`:** the netlist, the files it includes, the files of its `.stim` lines, its
  [board](pcb-coils.md) with config, its project file, the files of `--reuse`,
  `--cosim` and `--power`, the files of the part libraries.
- **Other commands**, each with its own inputs: `convert -o`, `import asc -o`, `test -o`, `report --pdf`,
  `robust --json`, `emi --json` and `--png`, `trace --html`, `mech --json` and `--png-dir`, `route --out` and `--json`,
  `layout --loss-out`, `--png`, `--view`, `--csv`, `--netlist` and the images of `--png-every`. A config with the old default name (`mspice-layout.toml`,
  `mspice-mech.toml`) is protected when it is read. For `report --pdf` the results, their waveforms and
  their netlists are inputs; for a file that ends with `.pdf` only the project file, the netlist with its
  included files and `[report] sources` are checked.
- **Same file:** by the file, not by its name: `./x.cir`, a symbolic link, on Linux and macOS also a hard
  link. Devices and pipes such as `/dev/null` and `/dev/stdout` are not checked.
- **Not found:** a hard link on Windows; on a file system without upper and lower case two new files whose
  names differ only in case; images of `layout field` in the folder of `--png-dir`; symbol files of `import asc`; a data file of a library
  [dependency](library.md) outside of the `--library` folders; files named in the `--cosim` file. A file
  that another program changes between the check and the writing is not protected.

## Warnings

A doubtful result gives one line per reason on standard error, before any
simulation error. Exit code and CSV do not change. Same with `--cosim`;
`lohuwika test` puts `<test name>: ` in front.

| Case | Text |
|---|---|
| No operating point found | `warning: Operating point not found; transient starts from 0 V.` |
| `--fixed-step` with a maximum step above a fifth of the stop time | `warning: Coarse fixed step: fast dynamics may be lost; use adaptive mode or smaller step.` |

Notices of the engine follow after the run in the same form, with `notice: `: a
[SPI clock above the maximum](power-monitor.md#spi-and-alert) or an
[I²C time that is too short](power-monitor.md#i2c). `lohuwika robust` does not print them.

## Corners of sources

A step ends at every corner of a PULSE and PWL source, whatever the largest step is: no pulse is lost or cut. That holds late in
a long run too: only corners closer together than about 2e-15 of the time (7 ps after an hour), or 1 fs (PWL) and 0.1 ps (PULSE) early
in a run, count as one (LoHuWiKa#400). Before LoHuWiKa#393 a corner after the end of a period could be missed. Then single pulses were
too small when the largest step was larger than a pulse. Such runs give other results now; runs with smaller steps can change in the
last digits.

The error of a step inside of a short pulse counts too. Before LoHuWiKa#403 steps below a millionth of the largest step were taken
whatever their error was: a pulse of 2 ns with a largest step of 1 s could lose 6 % of its charge.

## Fixed steps (`--fixed-step`)

Steps of the `.tran` maximum step instead of the adaptive step control. Since LoHuWiKa#364 on the
compiled solver, 3 to 8 times faster, as `.options method=gear`.
Shorter steps only where needed:

- Breakpoints of V and I sources (PULSE, PWL corners) and switch events.
- Source ramp into a nonlinear node: half-step check against the linear
  interpolation. A node that jumps inside the step (B source with a
  threshold) is placed to `1e-9` of the maximum step (LoHuWiKa#117). A node
  that bends without a jump and never meets the check stops the run:
  `source-ramp interpolation tolerance not reached`.
- Jump of a B source (comparison, step in `time`): the step is redone with
  adaptive steps (`abstol`, `reltol`) until a full maximum step meets the
  error tolerance again, then fixed steps resume (LoHuWiKa#119). Without this
  an unresolved LC behind the jump rang at the step rate and a current sense
  rectified the ringing.
- Switch event (`S` element or gate driver changes state): after the event
  step the run settles the same way, adaptive steps until a full maximum step
  meets the error tolerance (LoHuWiKa#137, decision
  [2026-12-11-119-switch-settling](../../decisions/closed/2026-12-11-119-switch-settling.md)).
  Without anything reactive behind the switch the steps only grow back from
  the restart step (doubling), a few extra samples per event.
- A diode turns on inside the step (`trap` only): the step is repeated as two
  half steps. If the current of a capacitance differs by more than 10 % of the
  largest one, the run settles the same way (LoHuWiKa#160). Without this that
  current changes its sign at every step.
- Newton's method fails in a circuit with inductors, or a node joined to an inductor never meets the
  check of a source ramp: the step is redone with adaptive steps of backward Euler until a full
  maximum step meets the error tolerance (LoHuWiKa#281). When diodes stop the current of an inductor, the voltage `L di/dt` jumps
  at any step size. If the adaptive steps fail too, the run stops with the error of the fixed step.

## Small steps

Tickets: LoHuWiKa#223, LoHuWiKa#224, LoHuWiKa#160. Adaptive steps, both solvers.

- The local error is checked at the nodes with a capacitance and at the
  inductor currents. For a node voltage the absolute tolerance is at least
  2e-11 V, a smaller `abstol` holds for currents and for Newton's method.
- A rejected step below 1e-5 of the maximum step is judged by what the circuit
  stores: voltages of the capacitances, currents of the inductors. Node
  voltages are mostly rounding there. This holds until a step reaches 1 % of the
  maximum step.
- Nodes with a capacitance that only inductors join to ground: the same
  already below 1 % of the maximum step, if no other node misses the tolerance.
  Back at 1 %, one step of backward Euler clears the ringing of the trapezoid
  rule at these nodes.

## Stepwise run (Rust API)

Ticket: LoHuWiKa#029. `lohuwika_core::sim::circuit::Transient` runs a circuit in
pieces; `Circuit::run` is one piece to `stop`. No CLI option.

- `Transient::new()`, then `start(&circuit, &settings)`: t = 0, operating
  point if asked, first sample.
- `advance_to(t)`: run on to `t <= stop`. A `t` before `stop` is a
  breakpoint: the run lands on it and restarts with a short first-order
  step. So pieces give the same samples, bit for bit, as one run with
  breakpoints at the piece ends, not as one run without them. `t` equal to
  the current time: nothing happens, no sample.
- `snapshot()`: full state (voltages, branch currents, charges and history,
  switch and gate-driver states with scheduled changes, step size,
  predictor history, step count, piece ends, counters, linear solver with
  factors). Cloneable, `size_bytes()`, independent of the `Transient`.
  Samples are not copied, only their count.
- `restore(&snapshot)`: back to that state; later samples are removed. The
  same `advance_to` calls then give the same samples, bit for bit. The
  snapshot stays usable. The step log (`Settings::steplog`) is not rewound.
- `result()`: samples and counters so far.

Errors are `lohuwika_core::Error` values; the message starts with the code.

| Code | Text |
|---|---|
| E0350 | `E0350: advance_to: time <t> is before current time <t0>`; current time = last `advance_to` target (0 after `start`) |
| E0351 | `E0351: restore: snapshot belongs to another circuit` (also with `resume`): snapshot of another `Circuit` object, or the circuit changed since (unknowns, devices, junctions); state unchanged |
| E0352 | `E0352: <method> called before start` with `<method>` `advance_to`, `snapshot`, `restore` or `result`; also after a failed `start` |
| E0353 | `E0353: advance_to: simulation failed at t=<t>: <engine message>`: `<t>` last accepted point, engine message as from `Circuit::run`; state stays at the last accepted step, samples up to it kept, `restore` works |
| E0354 | `E0354: advance_to: time <t> is after stop time <stop>`; `E0354: advance_to: time must be a number, got NaN` |

Times: Rust `f64` display (shortest exact form, e.g. `0.0001`, `inf`).

## Pin drivers and runs without piece ends (Rust API)

Ticket: LoHuWiKa#057 (co-simulation, [cosim.md](cosim.md)). No CLI option of
its own.

- `Circuit::pin_driver(net, PinDrive {low, high, ohms, edge}, high_at_start)`:
  logic output on `net`. Built as resistor `ohms` net to ground plus current
  source `level / ohms` into the net (Norton form of an ideal source behind
  `ohms`; no extra node). `edge` > 0: a level change is a linear ramp of
  `edge` seconds from the boundary on, cut at the next boundary; ramp ends
  are breakpoints. `edge` 0: ideal step (an ideal step into a diode can
  fail Newton at any step size). Returns the driver index. Error texts:
  `pin driver needs finite levels and a positive finite resistance`,
  `pin driver needs a finite edge length of at least 0`.
- `Transient::drive(driver, DriveSegment)`: level schedule. Segment = start
  in ps plus `(level, duration_ps)` items, once (then `idle`) or repeated.
  A segment replaces the ones that start at or after its start. The level
  changes just after each boundary (at the boundary time the old level
  holds); boundaries are breakpoints. Snapshots hold the schedule.
- `Circuit::load_driver(a, b, first, edge)` (LoHuWiKa#106): current source from `a`
  through the source to `b`, `LoadSegment` `first` from t = 0 on. `Transient::load(driver,
  LoadSegment {start_ps, amps, peaks})` changes it: constant current plus peaks
  that add up, reached over `edge` seconds. `LoadPeak {shape, amps, width_ps,
  period_ps}`: `Triangle`, `Pulse` (rise and fall 5 % of the width each) or
  `Burst(n)` (n triangles in the width); without `period_ps` one peak at the start
  of the segment. The current has no steps, all corners are breakpoints. Pin and
  load drivers share the index. Snapshots hold the schedule.
- `Circuit::analog_driver(net, ohms, edge)` (LoHuWiKa#243): source with a free voltage behind
  `ohms`, off at the start (no current, 1e-12 S to ground). `Transient::analog(driver,
  AnalogSegment {start_ps, volts})` changes it, `volts` `None`: off. A change
  takes `edge` seconds from the values at the start of the segment: the voltage in a linear
  ramp, the conductance (on, off) by equal factors in equal times. `edge` 0: step. Shares the index with the other drivers. Snapshots
  hold the schedule. Error texts: `analog driver needs a positive finite resistance`,
  `analog driver needs a finite edge length of at least 0`.
- `Transient::advance_past(t)`: run until the time reaches `t`, without a
  breakpoint at `t`; returns the time reached (the end of the last step).
  Pieces give the same samples, bit for bit, as one run without pieces.
  Errors E0352 to E0354 as for `advance_to`, with `advance_past` in the text.

| Code | Text |
|---|---|
| E0355 | `E0355: drive: unknown pin driver <k>, the circuit has <n>` |
| E0356 | `E0356: drive: start <t> is before current time <t0>` |
| E0357 | `E0357: drive: <problem>`; problems: `item duration must be at least 1 ps`, `repeat needs at least one item`, `end of the items is beyond the time range` |
| E0358 | `E0358: power_monitor: no power monitor '<name>'` |

E0355 to E0357 also with `load` for `drive`; E0355: `E0355: load: unknown load driver <k>, the
circuit has <n> drivers`. E0357 problems there: `current must be finite`, `peak current must be
finite`, `a burst needs at least one peak`, `peak width is too short for its shape`, `peak period
must not be shorter than its width`.

E0355 to E0357 also with `analog` for `drive`; E0355: `E0355: analog: unknown analog driver <k>, the
circuit has <n> drivers`. E0357 problems there: `voltage must be finite`, `voltage divided by the
resistance must be finite`.
