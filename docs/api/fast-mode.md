# Fast mode (`lohuwika run --fast`)

Ticket: LoHuWiKa#164. The fast mode trades accuracy for time. It is never on by
itself: only `--fast` or `.options fast=` switch it on, and every fast run says so
on standard error.

```text
$ lohuwika run --fast -o out.csv filter.cir
notice: fast mode, level 2: reltol 1e-3, larger errors than normal; resonators and oscillators may drift
```

## Switching it on

| Where | Form | Meaning |
|---|---|---|
| command line | `--fast` | level 2 |
| command line | `--fast=1`, `--fast=2`, `--fast=3` | level 1 (closest to normal) to 3 (fastest) |
| netlist | `.options fast=1`, `fast=2`, `fast=3` | the same; the command line wins |
| command line | `--max-step <seconds>` | largest step, in both modes; wins over the `.tran` tmax. Units as in the netlist: `2u` |

## What becomes less accurate

| Level | `reltol` | `abstol` | points per period of an oscillation | faster, 25 long circuits | resonator chain: signal / frequency error | LC ring: signal / frequency error |
|---|---|---|---|---|---|---|
| normal | 1e-4 | 1e-8 | - | 1.0 | 0.10 % / 3e-6 | 0.04 % / 1e-5 |
| 1 | 3e-4 | 1e-6 | 200 | 2.3 times (1.2 to 30) | 1.1 % / 3e-5 | 0.30 % / 6e-5 |
| 2 | 1e-3 | 1e-6 | 100 | 2.6 times (1.1 to 33) | 2.3 % / 7e-5 | 0.42 % / 9e-5 |
| 3 | 3e-3 | 1e-6 | 50 | 3.0 times (1.2 to 43) | 4.2 % / 1.3e-4 | 1.2 % / 2.7e-4 |

Measured 2026-12-17 on Linux (LoHuWiKa#164): `scripts/bench/suite50`, long circuits without
`tmax`, wall time median of 5 (level 2) or 3 runs against the normal mode. Errors:
`filt_l2_resonator_chain60` and `osc_l1_ring_lc` against a run with `reltol=1e-6` and a tenth
of the step; signal: worst node, nRMS; frequency: worst of 12 nodes, time scale that fits
best. On 23 long circuits the reference branch measured the worst node below 1 % in 22
(normal), 21, 20 and 19 (levels 1 to 3). Your circuit can gain less or more.

- Larger tolerances: each step may be off by about `reltol` of the signal. Over a long run
  the errors of the steps add up.
- Larger steps: without `tmax` in `.tran` the largest step is `(tstop - tstart) / 50`;
  `tstep` is then only the print step. A `tmax` in the netlist stays valid.
- Phase of free oscillations: the trapezoid rule makes each period a little too long. A
  free oscillator adds this up over all periods. Coupled Colpitts oscillators of suite50:
  13 % worst signal error at level 3 (1.2 % already in normal mode).
- Values you give in the netlist win over the level: `.options reltol=`, `abstol=` and the
  `tmax` of `.tran`.

## Guard against drifting oscillations

At every level the step control looks at the last four points of every node. A sampled
sine has a typical shape there (the third difference is `-(w h)^2` times the first); an
oscillation that lasts at least two periods limits the step to period / points (table
above). The guard never makes the step finer than the normal mode would. Sine sources limit
the step to a tenth of their period. Edges of pulse and PWL sources are hit as in normal
mode.

### Oscillators and resonators, measured

LoHuWiKa#202, 2026-12-22, Linux. Fast against normal mode: largest difference of the peak-to-peak
value and of the period over the second half of the run. Counted are the nodes that swing: at
least 10 % of the largest peak-to-peak value of the circuit. The limit for the netlists as they are
is 1 % (`crates/lohuwika-cli/tests/fast_drift.rs`).

| Circuit | Amplitude, level 1 / 2 / 3 | Period, level 1 / 2 / 3 |
|---|---|---|
| lossless LC tank, 1000 periods, no tmax | 0.000 / 0.000 / 0.002 % | 0.023 / 0.022 / 0.098 % |
| the same, tmax = period / 100 | 0.000 / 0.000 / 0.000 % | 0.003 / 0.005 / 0.005 % |
| 6 `osc_*` netlists of suite50, worst | 0.14 / 0.20 / 0.28 % | 0.009 / 0.073 / 0.084 % |
| 6 `lc_*` netlists of suite50, worst | 0.34 / 0.42 / 0.27 % | 0.008 / 0.004 / 0.003 % |

Without the `tmax` of the netlist the steps are larger, and so is the drift: `osc_l1_ring_lc` 0.5 /
0.8 / 2.2 %, `osc_l2_colpitts_ring` (24 coupled oscillators, beating) 14 / 11 / 11 % of amplitude.
Give a `tmax` of about a hundredth of a period for coupled oscillators.

Nodes with little ripple can differ more than the oscillation: a blocked base with 9 mV in
`osc_l2_colpitts_ring`, whose tanks swing 17 V, differs by 1.2 % at level 2. There the normal mode is
17 % away from a run with `reltol=1e-6` and a tenth of the step.

## When the run gets into trouble

| Case | What happens |
|---|---|
| Newton iteration fails at a level | the run starts again at the next finer level, then in normal mode; `notice: fast mode: Newton iteration failed, result computed at level <n>` |
| circuit runs on the general solver (`--timing` shows `fallback`) | normal mode: `notice: fast mode off: the general solver (<reason>) has no guard against drifting oscillations, result computed in normal mode` |
| `--cosim` or `--power` | normal mode, with a notice |
| `.options method=gear` | normal mode: `notice: fast mode off: method=gear has no guard against drifting oscillations, result computed in normal mode` |
| other simulation error at a fast level | the usual text plus `; try without --fast or a lower level` |

## Errors

| Case | Message | Exit |
|---|---|---|
| `--fast=0`, `--fast=4`, `--fast=x` | `lohuwika: error: option --fast needs 1, 2 or 3` | 2 |
| `--max-step 0`, negative, not a number | `lohuwika: error: option --max-step needs a positive time in seconds` | 2 |
| `--fast` with `--fixed-step` | `lohuwika: error: --fast cannot be used with --fixed-step` | 2 |
| `.options fast=7` | `<file>:<line>: error: .options fast: expected 1, 2 or 3` | 1 |
| `.options fast=` with `--fixed-step` | `<file>:<line>: error: .options fast: fast mode cannot be used with --fixed-step` | 1 |

## Run report

`--report json` gets `"mode": "fast"`, `"fast_level_asked"` and `"fast_level"` (the
level of the result, `null` in normal mode after a fallback). JUnit gets the same as
`<properties>` of the test suite. Without fast mode the report has none of them
([report.md](report.md)).

## When not to use it

- Frequency or phase of an oscillator: use the normal mode.
- High-Q filters and resonators: their ringing may drift.
- Final verification, sign-off and every result you hand on: use the normal mode.
- Small step-up converters at level 3: one suite50 circuit needed a finer level (the run
  repeats it by itself, see above).

Good uses: a first look, parameter sweeps by hand, checking wiring and start-up.
