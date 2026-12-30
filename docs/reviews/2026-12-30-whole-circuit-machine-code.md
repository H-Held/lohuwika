# Experiment: the whole circuit step as machine code

Date: 2026-12-30. Requested by Henry. Base `5df3ae9e`, branch
`ticket/359-whole-step-machine-code`. Prototype, off by default. Ticket: LoHuWiKa#359, next steps: LoHuWiKa#364.

**Recommendation: go, in small steps.** The loops around the equation system are the larger part
of the time. As machine code they make `solve_s` 1.09 to 1.77 times faster (geometric mean 1.32,
12 circuits), with the same output bytes. Most of it on nonlinear circuits comes from one part,
the residual check. No go for device equations and step control as generated code.

## Method

i7-8665U (4 cores), Windows, release build, `--threads 1`, CSV output. Every time in the tables
was measured alone: under a lock that kept the other agents' benchmarks away, versions alternating,
median of 5 runs, CPU load before each block 3 to 27 % (`opamp_l1` speed: 51 %). Split: temporary
time stamp counters around every part, not in the branch.

Circuits: `scripts/bench/suite50/netlists` and the new `scripts/bench/mos_full_bridge.cir` (4
MOSFETs, body diodes, RL load). Linear: `rc_l1`, `rc_l3`, `lc_l1`, `filt_l1`.
Converters: `smps_l1`, `smps_l2`. MOSFETs: `cmos_l1` (adder). Diodes, BJTs, formulas: `diode_l1`,
`osc_l1`, `opamp_l1`, `timer_l1`.

## Where the time goes (measured, % of the time loop, today's code)

| Circuit | Programs (stamp, LU, solve) | Devices | Formulas | Residual check | Newton start | Companion, sources | Convergence | New state | Error estimate | Control | Rows |
|---|---|---|---|---|---|---|---|---|---|---|---|
| rc_l1 | 43.6 | 0 | 0 | 2.3 | 14.7 | 9.2 | 0 | 10.8 | 10.5 | 1.6 | 7.2 |
| rc_l3 | 37.1 | 0 | 0 | 2.4 | 9.8 | 11.9 | 0 | 14.0 | 13.6 | 2.1 | 9.0 |
| lc_l1 | 31.2 | 0 | 0 | 5.4 | 13.4 | 11.6 | 0 | 6.2 | 15.7 | 3.4 | 13.1 |
| filt_l1 | 20.2 | 0 | 0 | 25.4 | 8.8 | 9.8 | 0 | 8.3 | 17.8 | 2.7 | 7.0 |
| diode_l1 | 28.1 | 24.7 | 0.2 | 18.8 | 3.5 | 2.1 | 3.9 | 13.0 | 3.1 | 0.7 | 1.8 |
| smps_l1 | 13.3 | 13.0 | 0.8 | 32.7 | 2.9 | 7.3 | 4.7 | 9.5 | 7.0 | 4.5 | 4.2 |
| smps_l2 | 30.0 | 4.1 | 0.2 | 30.7 | 4.0 | 7.7 | 3.9 | 5.7 | 6.9 | 2.1 | 4.7 |
| mos_full_bridge | 14.1 | 23.3 | 2.2 | 22.2 | 2.7 | 7.3 | 5.9 | 7.0 | 5.7 | 5.5 | 4.2 |
| cmos_l1 | 21.2 | 12.9 | 0.2 | 29.5 | 6.3 | 11.7 | 1.8 | 9.1 | 3.8 | 1.1 | 2.5 |
| osc_l1 | 20.8 | 1.7 | 0.2 | 30.7 | 7.8 | 9.5 | 3.4 | 7.4 | 8.9 | 2.0 | 7.3 |
| opamp_l1 | 23.6 | 30.8 | 0.3 | 19.4 | 2.5 | 0.5 | 2.9 | 15.4 | 2.6 | 0.3 | 1.7 |
| timer_l1 | 13.5 | 21.6 | 16.5 | 26.0 | 2.6 | 0.9 | 2.8 | 11.6 | 2.6 | 0.5 | 1.5 |

- **Matrix stamping is compiled already.** It is interleaved with the factorisation, so its time
  cannot be split. Counted summands per Newton iteration, stamping against elimination: `smps_l1`
  66 / 149, `diode_l1` 1196 / 1491, `timer_l1` 1747 / 1781, `opamp_l1` 8777 / 5650, `cmos_l1`
  2202 / 864.
- "New state" includes the junction charges, which run in the AVX2 loops already.
- **CSV output** is outside of this table. It took 0.25 to 1.2 s next to 0.26 to 1.6 s of solving (bridge: 1.3 and 2.5 s).

## Limit and result

Limit: programs, devices, formulas and rows stay as they are, all other parts cost nothing. This is
calculated and cannot be reached. It is too high for `diode_l1`, `opamp_l1` and `timer_l1`, because
their charges count as free.

| Circuit | Limit | today ms | prototype ms | Gain `solve_s` | Gain whole command | Control without generated code |
|---|---|---|---|---|---|---|
| rc_l1 | 1.97 | 474.3 | 321.6 | **1.47** | 1.15 | 1.23 |
| rc_l3 | 2.17 | 459.4 | 323.4 | **1.42** | 1.01 | 1.13 |
| lc_l1 | 2.26 | 261.8 | 173.8 | **1.51** | 1.14 | 1.28 |
| filt_l1 | 3.68 | 357.7 | 202.4 | **1.77** | 1.57 | 1.23 |
| diode_l1 | 1.82 | 1319.9 | 1191.6 | **1.11** | 1.14 | 0.96 |
| smps_l1 | 3.19 | 925.7 | 709.4 | **1.30** | 1.17 | 1.04 |
| smps_l2 | 2.56 | 716.7 | 554.3 | **1.29** | 1.11 | 1.07 |
| mos_full_bridge | 2.28 | 2494.6 | 2103.4 | **1.19** | 1.11 | 1.01 |
| cmos_l1 | 2.72 | 1569.6 | 1265.9 | **1.24** | 1.13 | 1.00 |
| osc_l1 | 3.33 | 345.7 | 237.2 | **1.46** | 1.09 | 0.93 |
| opamp_l1 | 1.77 | 982.1 | 862.7 | **1.14** | 1.08 | 1.02 |
| timer_l1 | 1.88 | 940.9 | 859.8 | **1.09** | 1.05 | 0.98 |

- "Whole command" includes writing the CSV file. The disk time varies by up to 0.4 s between
  versions, so this column is rough.
- Control: all of LoHuWiKa built for AVX2, and no Newton start for linear circuits. It shows what
  is possible without a code generator: a good part of the gain on linear circuits, nearly
  nothing on nonlinear ones.
- By part (split measured again with the prototype): residual check 1.4 to 8 times faster, on
  nonlinear circuits 1.4 to 2.3; error estimate 1.9 to 3.4 times.

**Same bits: yes.** CSV of `lohuwika run` byte for byte equal for all 50 netlists of suite50 and
`rc_ladder_300.cir`, each with `--threads 1` and `auto`: 102 of 102 pairs.
Also equal: `mos_full_bridge` with one core.

## Prototype

`LOHUWIKA_STEP=code`; code in `compiled/code/whole.rs`, below the marked module `code`.

- Linear circuit: companion sources, right-hand side and solution, new state in one straight-line
  program; the error estimate is a second one.
- Nonlinear circuit: programs for companion sources, capacitor currents, residual check and error
  estimate around the unchanged Newton loop. A whole Newton iteration was not built.
- The switch state needs no program of its own: the switches are values in the memory.
- Fallback to today's loops: no machine code (`LOHUWIKA_CODE=table`, other systems), saturating
  inductors, changed unknowns (325), more than one core. A plan from the plan cache has no whole
  linear step, only the other programs.

Observation: the residual check, old and new, accepts an infinite solution value in some rows
(`inf <= 1e-9 * inf`). Whether it can reach a result was not examined.

## Other modes

Only the time per Newton iteration of `method=gear` was measured (general against compiled solver):
`rc_l3` 30.9 / 6.7 us, `smps_l1` 4.3 / 1.2, `smps_l2` 20.6 / 6.1, `osc_l1` 35.1 / 7.7,
`cmos_l1` 39.3 / 7.6. That is 3.4 to 5.1 times. The rest is estimated from reading the code.

| Mode | Today | Reuse | Work | Gain (estimated) |
|---|---|---|---|---|
| Gear, fixed step | general solver | same programs, other companion formula and step control | medium | 3 to 4 times |
| Shooting | general transient, many periods | same, with its fixed time grid | large | up to 3 to 4 times on the periods |
| `.op` | general solver; the start of `.tran` uses the code | operating point of `run.rs` | medium | small: runs take milliseconds, the plan costs about 1 to 46 ms |
| `.dc` | new general engine per point | one plan for all points | medium | 2 to 4 times with many points |
| `.ac` | own complex LU per frequency | encoder and pivot order, but complex numbers are new | large | 2 to 3 times with many frequencies |
| noise | as `.ac`, transposed solve | after `.ac` | small after `.ac` | as `.ac` |

Results of these modes would change in the last digits (another pivot order), so each needs the
golden comparison.

## Proposed tickets

1. **Residual check as machine code**, on by default, also for several cores. Largest part of
   nonlinear circuits, smallest change. After 192 is merged (same files).
2. **No Newton start for linear circuits.** Dead work today, 9 to 15 % of the four linear
   circuits; a few lines of Rust, same bits.
3. **Whole linear step, companion sources and error estimate** from this prototype.
4. **Gear and fixed step on the compiled solver.** Largest gain per circuit, but only for these
   modes.
5. **Faster CSV output.** For linear circuits it takes longer than solving.

No go: device equations as generated code (vectorised already, the encoder is scalar) and step
control (0.3 to 5.5 %).
