# Periodic steady state by shooting (`lohuwika run --shoot`)

Starts a run in the periodic steady state, without a simulation of the start-up. For converters and other
circuits with a known period and a long settling time. Ticket: LoHuWiKa#030.

```sh
lohuwika run --shoot 1e-5 buck.cir -o buck.csv
```

Period not known: name a signal, and the run finds it first (LoHuWiKa#173).

```sh
lohuwika run --shoot auto --steady "v(sw)" buck.cir -o buck.csv
```

| Option | Meaning |
|---|---|
| `--shoot auto` | Take the period from the pattern of `--steady <signal>` ([below](#period-from-a-signal-auto)) |
| `--shoot <seconds>` | Period, above 0, units as in the netlist (`10u`). Every source must repeat with it from t = 0. A multiple of the shortest period works too |
| `--shoot-iter <n>` | At most n iterations, at least 1 (default 20) |
| `--jobs <n>` | Simulate up to n periods at the same time, at least 1 (default: `--threads`, else the cores the process may use). The output is byte for byte the same for every n |
| `--shoot-tol <rel>` | Largest difference between start and end of the period relative to the value, above 0 and below 1 (default 1e-6). `abstol` is added |

Needs `.tran`. The stop time stays; it must be at least one period. Without `--shoot` nothing changes.

## Output

The time starts at 0 in the steady state and goes to the stop time of `.tran`. The CSV has the usual columns.
Before the header is one comment line:

```text
# shooting: period=1e-05 s, iterations=4
time,v(vin),v(drive),...
```

- The first row has the states found. Its other columns (nodes without a capacitance, source currents, pin
  currents) are those at the end of the period (LoHuWiKa#299).
- `lohuwika emi` and `lohuwika layout loops --sim` skip this line. Other programs: skip lines that start with
  `#` (`comment="#"` in pandas).
- `.meas`, `.check`, `.fft`, `--save`, `--window` and the reports work as in every run. `.meas` from t = 0 sees
  the steady state.

## Period from a signal: `auto`

1. A normal run looks for the pattern as with [`--steady`](steady.md), until it is settled. Every option of
   `--steady` counts. `--steady-stop` changes nothing here, `--steady-extra-cycles` makes the search longer.
2. **Exact period.** The detection is right to about 1e-3, shooting needs more. When a `pulse` or `sin` source has a
   period, or a whole part up to a 100th, within 1e-3 of the detected one, its exact value is used; of
   several the longest.
3. The run goes on to the next whole number of periods, where the sources are as at t = 0. The shooting starts in
   this state.

One line on standard error, before anything of the shooting. The comment of the CSV names the signal:

```text
shooting: period 1e-05 s detected on 'v(sw)' at t=0.002730005002 s
# shooting: period=1e-05 s (auto, probe v(sw)), iterations=3
```

- **Same solution** as `--shoot` with the printed period, to about `--shoot-tol`: the start is another one, so the time
  steps and the last digits differ.
- **Take a clock or switching node.** An output that still drifts moves its own edges.
- **A wrong period is no silent success.** The checks of a given period hold here too: every source must
  repeat (E0366, or a warning beside E0360). The watched signal must still move in the solution (E0368). When
  the solution repeats after a part of the period, a notice tells it.
- **Free-running circuits:** no source gives the exact period, so the usual `--shoot-tol` often ends with
  E0360 and a warning. `--shoot-tol 1e-3` accepts what the detection can give. The start is some
  point of the cycle.
- The search runs on the general solver to the settled state, so `auto` saves no start-up. It is for a period you do
  not know. When you know it, `--shoot <seconds>` is faster.

## How it works

- **State:** the voltage of every node with a capacitance (capacitor, junction, MOSFET) and the current of
  every inductor. `Phi(x)` is the state one period after a start in the state `x`.
- **Newton** on `x - Phi(x) = 0`. It starts from the operating point (with `uic`: from `.ic`). The matrix of
  derivatives comes from one more period per state, each with the same time steps as the first one. It is used
  again while the residual falls to a tenth or less per iteration. A step that does not help is halved, up
  to 3 times; then the simulation goes on for one period instead.
- **Threads** (LoHuWiKa#200): the periods with one state changed do not depend on each other and run at the same time, at
  most one thread per state plus one. How far a state is changed follows from its size in the period from the start `x`. So
  that period comes first; next to it run only the check period and the states that are small enough for the smallest
  change. Every thread has a circuit of its own and starts each period from the same copy of the run. So the bits do not
  depend on the number of threads or on their order. The first period, which finds the time steps, runs alone, and so does
  the output.
- **Residual:** the largest `|x - Phi(x)| / (abstol + tol * |x|)` over all states. Converged: the residual is
  at most 1, and the way that is left is within the accuracy of the run (`reltol`, `abstol`). So a
  slow state that hardly moves per period does not count as settled.
- **Check:** then a second period, from t = one period on, must end in the same state within the accuracy of the
  run. Every source is compared with itself one period later.
- **Iterations** counts how often `x - Phi(x)` was looked at. A circuit at rest needs 1.
- Largest step: at most a 50th of the period, also in the run after it. The solver is always the general one, and
  `--fast` is off: the output is slower than the same time without `--shoot`. The gain is the start-up that is
  not simulated, so set the stop time to the few periods you need.

## Limits

- **Memory that is no state:** state machines of parts, power monitors and delayed sources (Laplace with a
  delay) are refused with E0365. Laplace sources without a delay work. Switches with hysteresis and gate
  drivers work: they start as they ended the period before.
- **Undamped ringing:** a converter in discontinuous mode whose switching node rings without a
  damping part may end with E0360. Its phase at the end of the period depends on everything. Add the real
  damping (a snubber, or the resistance of the inductor).
- **No damping at all:** an ideal inductor across a source keeps the direct current it starts with, and a
  node between capacitors only keeps its charge. No single solution: E0363.
- **Unstable solutions:** Newton also finds a periodic solution that a real circuit leaves, for example with
  subharmonic oscillation of a current-mode control. Compare with a normal run when in doubt.
- Oscillators without a source: use `--shoot auto` with a larger `--shoot-tol`, or `--steady`
  ([steady.md](steady.md)).
- A source that changes after the second period (a load step) is fine: the run starts in the steady state before
  it. A notice names the source.
- Not with `--steady` (except `auto`), `--cosim`, `--power`, `--reuse`, `--format bin` (the file has no place for the comment),
  `.step`, `--mc`, `--wc`, `.op` and `.dc`. `--cache` is off.

## Rust API

`Circuit::shoot(&settings, &ShootSettings::new(period))` gives a `ShootResult`: `x0` (state at t = 0), `states`
(their names), `phi` (state-transition matrix over one period at `x0`: `phi[i][j]` is the change of state `i` at
the end per change of state `j` at the start), `residual`, `iterations`, `period`. With `Settings::shoot` a run
starts there, and the result is in `SimResult::shoot`.

`Circuit::find_period(&settings, &mut warning)` looks for the pattern of `Settings::pattern` and gives a
`FoundPeriod`: `period_s`, `from_source` (exact), `report`, and `start` for `ShootSettings::start`.

A circuit cannot be shared between threads. With `Settings::copies` (`CircuitCopies::new(|| Some(build_the_circuit()))`)
each further thread builds it again; `Settings::threads` is the limit, 0 is automatic. Without `copies`: one thread. A
copy with another `Circuit::describe_json` does no work. The text does not have the
functions of behavioural sources, so `build` must give the same circuit.

## Codes

Exit code 1 without an output file, except E0362: 2.

| Code | Text |
|---|---|
| E0360 | `<netlist>: error[E0360]: shooting: no convergence after <n> iterations, residual <r>` |
| E0361 | `<netlist>: error[E0361]: --shoot auto needs --steady <probe>` |
| E0362 | `lohuwika: error E0362: shooting: period must be > 0` |
| E0363 | `<netlist>: error[E0363]: shooting: circuit has no periodic solution near the start (period map singular)` |
| E0364 | `<netlist>: error[E0364]: shooting: no period detected on '<signal>' before t=<stop> s` |
| E0365 | `<netlist>: error[E0365]: shooting: <part> has a memory that shooting cannot set` |
| E0366 | `<netlist>: error[E0366]: shooting: source between '<net>' and '<net>' does not repeat with the period <T> s` |
| E0367 | `<netlist>: error[E0367]: shooting: period <T> s is longer than the run of <stop> s` |
| E0368 | `<netlist>: error[E0368]: shooting: '<signal>' does not repeat its pattern in the solution, peak-to-peak <a> instead of <b>` |

- **E0360 explained:** the state at the end of the period still differs from the one at its start. Most often
  the period is wrong; a warning then names a source that does not repeat with it. That can also
  be a `pulse` with a delay whose first pulse reaches into the second period: at t = 0 the pulse before it is
  missing. Else raise
  `--shoot-iter`, or see "Undamped ringing" above.
- **E0361 explained:** `auto` takes the period from a signal. Name one, best a clock or a switching node.
- **E0362 explained:** the period is a time in seconds above 0. For a circuit at rest every period works.
- **E0363 explained:** a state gets the same change in every period and never settles, for example a capacitor that a
  current source charges, or it can have any value. Give it a path that discharges it.
- **E0364 explained:** the signal has no edges, or its cycle still changes at the stop time of `.tran`. Take another
  signal, a longer `.tran` or a larger `--steady-tol`, or give the period.
- **E0365 explained:** the named part remembers more than voltages and currents. Use a normal run, with
  `--steady-stop` to end it when settled.
- **E0366 explained:** the circuit settles, but the named source is another one in the second period.
  Give the common period of all sources.
- **E0367 explained:** the output must show at least one period. Raise the stop time of `.tran`.
- **E0368 explained:** the shooting found a solution in which the signal of the search stands still or moves less than half as
  much. Most often the period is wrong: a circuit at rest repeats with every period.
