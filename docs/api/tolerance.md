# Tolerance analysis: `--mc`, `--wc`, `.tol`

LoHuWiKa#063. Real parts differ from their nominal value. `lohuwika run --mc <n>` runs the
netlist n times with random values of every R, C and L; `--wc` runs the worst-case corners.
Each run is a full run as in [step.md](step.md); the measurements
([measurements.md](measurements.md)) give statistics and, with `.check`, the yield.

```spice
* divider
V1 in 0 10
R1 in mid 1k
R2 mid 0 1k
.tol r 1
.tran 1u 10u
.meas tran vmid find v(mid) at=5u
.check vmid min=4.98 max=5.02
```

```text
$ lohuwika run --mc 1000 --seed 1 -o mc.csv divider.cir
name | unit | min     | max     | mean    | sigma     | yield
vmid | V    | 4.95404 | 5.04833 | 4.99977 | 0.0198148 | 658/1000
error E1001: yield 658/1000
```

## `.tol`

`.tol <element|type> <percent> [dist=uniform|gauss]`

- `<element>`: an R, C or L by its flattened name (`r1`, `r.x1.r2` inside instance `x1`);
  `<type>`: `r`, `c` or `l` for all of that letter. An element line wins over a type line.
- `<percent>`: 0 or more, below 100. 0 keeps the nominal value.
- `dist=uniform` (default): any value in nominal ± percent, all equally likely.
  `dist=gauss`: normal distribution, percent = 3σ (a draw that is not positive is drawn
  again).
- Without a `.tol` line: R 1 %, C 10 %, L 20 %, uniform.
- Every R, C and L with a number as value is toleranced, also inside subcircuits. Parts of
  a part library (`--library`, `X... generic_resistor`) are not: their elements are not
  netlist elements, and `.tol x1 5` gives E1062. Without `--mc` and `--wc`, `.tol` lines
  change nothing.

## `--mc <n>` and `--seed <s>`

n runs, 1 to 100 000. Values come from a SplitMix64 generator with seed s; the same seed
gives the same CSV byte for byte, on every system and for every `--jobs`. Without
`--seed` the seed comes from the clock and is printed first: `notice: seed <s>`.

## `--wc`

- Up to 1024 corners (up to 10 elements with a tolerance above 0): every combination of
  lower and upper edge, `notice: worst case: method corners, <n> runs`. Corner 1 has all
  elements at the lower edge, the last element changes fastest.
- More corners: sensitivity method, `notice: worst case: method sensitivity, <n> runs`.
  One nominal run, one run per element at its upper edge; per measurement the corner that
  raises it most and the corner that lowers it most (each element at the edge its slope
  points to). Runs: 1 + elements + at most 2 per measurement. Exact when each measurement
  rises or falls monotonically with each element. Needs a `.meas` (E1064).

## Output

CSV: first column `run` (from 1), one column per toleranced element with its value in that
run, then the columns of the run. A run that fails gives the line
`run <i>: error <code>` instead of its rows; the other runs go on, exit 1 at the end.

Standard error: messages of a run follow a line `run <i>/<n>:`. Then one statistics table
over all runs: per measurement min, max, mean, sample σ over the runs where it is defined
(`warning: .meas <name>: undefined in <k> of <n> runs` otherwise) and for a `.check` the
yield `<passed>/<n>`. With a `.check` the last line is `yield <p>/<n>`, the runs that pass
every check; below n it is `error E1001: yield <p>/<n>`, exit 3. When a run failed, the
line `lohuwika: error: --mc: run <i>, ... failed` (or `--wc`) follows, exit 1.

`--live <target>` with `--mc`: every run and the statistics as JSON lines while the runs go on
([live.md](live.md)).

`--jobs`, the RAM budget, `-o <dir>/` and `--timing` as for `.step` ([step.md](step.md)). Not with `--mc` and `--wc`: `.step`, `--cosim`, `--power`,
`--reuse`, `--cache`, `--digits`, `--op-out`, `--report`, `--thin`
(exit 2, `lohuwika: error: <option> cannot be used with --mc`).

## Errors

| Code | Text | Exit |
|---|---|---|
| E1060 | `lohuwika: error E1060: choose --mc or --wc` | 2 |
| E1061 | `lohuwika: error E1061: --mc needs 1 to 100000 runs` | 2 |
| E1062 | `<file>:<line>: error E1062: .tol: unknown element '<e>'` | 1, nothing run |
| E1063 | `<file>:<line>: error E1063: .tol: <reason>` (syntax, percent, a target twice); in a run: `--mc and --wc needs a .tran analysis` | 1 |
| E1064 | `<file>: error E1064: --wc with more than 1024 corners needs a .meas` | 1, nothing run |
| - | `lohuwika: error: --seed needs --mc` | 2 |
| - | `lohuwika: error: --seed needs a whole number from 0 to 2^64 - 1` | 2 |
