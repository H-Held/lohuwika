# 018 - Steady-state and recurring-pattern detection

- Status: in-progress
- Difficulty: hard (observer hook in the transient loop, robust edge and period detection, no change of results)
- Task: ENG-12
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/018-steady-state-detection
- Merge into: dev
- Needs: none
- Related: LoHuWiKa#019 (reports the result), LoHuWiKa#007 and LoHuWiKa#008 (same transient loop, `transient.rs`), LoHuWiKa#029, LoHuWiKa#030, LoHuWiKa#031 (stepwise engine, shooting, period cache)
- Decision: none
- Version impact: Y

## Goal

Henry wants recurring electrical patterns detected: a circuit settles, then
repeats the same cycle. The engine shall tell when the cycle repeats (period,
settling time) so that later work (period cache, LoHuWiKa#019 progress info) can
stop simulating every cycle. This ticket only detects and reports. It never
changes the result: a run with detection gives bit-identical samples to a run
without it, up to the end of the run or, with `--steady-stop`, up to the stop.

## Findings (2026-12-17)

Measured 2026-12-16 on a Ryzen 9 9900X3D (2 x 6 cores), Windows 11, release build, with the
compiled solver of 162.

- Nothing recognises repeated behaviour today. Only the matrix factors of the last step are kept while step size and
  switch states stay the same.
- Tried: keep 16 sets of factors, found by step size and switch states. Hits below 3 % in 18 of 25 long circuits,
  because the step control gives a new step size almost every time (best: `filt_l2` 64 %, `osc_l1` 54 %, `osc_l3`
  28 %, `filt_l1` 14 %). Such a cache pays only with quantised step sizes (for example powers of `2^(1/4)`) or with
  step sizes kept while the error is between 0.3 and 1. Both change the time points: own decision.
- With repeating step sizes the saving is at most the share of the `PREP` program: 37 % of the matrix operations in `lc_l2`,
  31 % in `lc_l3`, 15 % in `lc_l1`, 12 % in `rc_l1`, 7 to 9 % in converters.
- The large gain is skipping whole periods (030, 031), not faster periods. The detection of this ticket is the key.
- The frequency of a lasting oscillation comes almost for free from the last four points: see 164,
  "Protection found and tested". Useful for `auto`, where no clock edge exists.
- Hook: with 162 the loop exists twice, in `transient.rs` and in `compiled/run.rs`. Put the observer behind
  `accept`, so that both use it.

## Requirements

- R1: CLI options on `lohuwika run`: `--steady <probe>|auto`, `--steady-tol <rel>`
  (default 1e-3), `--steady-abstol <abs>` (default 1e-6, in V or A), `--steady-cycles <n>`
  (default 3, at least 2), `--steady-stop` (end the run when settled),
  `--steady-extra-cycles <n>` (with stop: simulate n more cycles first, default 0).
- R2: Watched signal: `<probe>` is `v(net)` or `i(element)` (same names as CSV
  columns). Level = midpoint of minimum and maximum of that signal in the first
  window (first 3 rising edges are needed to define it; before that the level
  is the running midpoint). Rising edges are crossings of the level with hysteresis of 5 % of the
  amplitude; the crossing time is linearly interpolated between the two samples.
  `auto`: of all node voltages, take the one with the most rising edges in the
  run so far (ties: lowest node index) once at least `2*cycles+1` edges exist on any node.
- R3: Per period (from edge k to edge k+1) these metrics are computed for every
  node voltage and every element current in the CSV: minimum, maximum, mean, RMS
  over the period (trapezoid rule on the accepted steps) and the period length.
  A pattern is settled when for `cycles` consecutive periods every metric `m`
  satisfies `|m_k - m_(k-1)| <= abstol + tol * |m_k|`. Period length uses `tol` against the period.
- R4: Result object `PatternReport { probe, level, status, period_s, settled_at_s,
  settle_cycles, largest_change, largest_change_metric, edges_seen }`,
  `status` in `settled`, `not_settled`, `no_pattern`. Public in `lohuwika-core`
  (rustdoc example as doc test), printed by the CLI to stderr as one line
  `steady: settled at t=<s> s, period=<s> s, cycles=<n>` or
  `steady: not settled, largest change <x> in <metric> over last period` or
  `steady: no pattern`. CSV output unchanged.
- R5: Accuracy: the measured period of a 1 kHz square wave is within 1e-3 of 1 ms
  with adaptive and with fixed step 10 us.
- R6: `--steady-stop`: the run ends at the end of the last required
  period (plus extra cycles); the CSV ends there; every sample before it is
  bit-identical to the run without detection.
- R7: Without any option no code path of detection runs and the golden tests are unchanged.
- R8: Works on: switching regulator test circuit (buck converter from the
  existing benchmark/test circuits or a new one in `crates/lohuwika-cli/tests/data/steady/`),
  astable multivibrator, RC-filtered PWM.

## Edge cases and errors

Codes E0320-E0329 and W0320 reserved (assumed). Text format as in LoHuWiKa#010. Exit codes: E0321 (option value) 2, other E-errors 1, success 0.

- E0320 `steady: probe '<p>' not found` (before the run starts, exit 1, no CSV).
- E0321 `steady: --steady-cycles must be at least 2` ; `--steady-tol` <= 0: `steady: --steady-tol must be > 0`.
- W0320 `steady: no recurring pattern on '<p>': <n> rising edges, <2*cycles+1> needed` printed at the end when the watched signal has too few edges (DC circuit, no clock net); run result and exit code stay as without the option (0), status `no_pattern`.
- `--steady-stop` without `--steady`: usage error `--steady-stop needs --steady`.
- A signal that never settles (growing oscillation): `not_settled` at the end, exit 0, message of R4.
- Probe with fewer than `2*cycles+1` rising edges before the end: `no_pattern` and W0320.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/transient.rs`: read-only observer on accepted steps (rebase onto 007/008 if they merged first).
- `crates/lohuwika-core/src/`: new module `pattern.rs`; `lib.rs` export.
- `crates/lohuwika-cli/src/lib.rs`: options, message.
- `docs/` explain texts E0320, E0321, W0320; `CHANGELOG.md`; `docs/TASKS.md` row ENG-12.

## Out of scope

- Period cache, shooting, snapshot/restore (ENG-11, ENG-13, ENG-14).
- JSON progress output (LoHuWiKa#019).
- Detecting non-periodic patterns (chirps, digital protocols).

## Decisions and assumptions

- 2026-12-03: also `auto` mode and generic metrics (TASKS.md ENG-12 only names clock-net edges; Henry asked for recurring electrical patterns) (assumed).
- 2026-12-03: defaults `tol` 1e-3, `abstol` 1e-6, `cycles` 3 (assumed).
- 2026-12-03: no-pattern case is a warning, not an error (a valid run must not fail because of an optional diagnostic) (assumed; TASKS.md only says "clear message").
- 2026-12-21: one edge rule: `no_pattern` below `2*cycles+1` rising edges (7 by default), as W0320, C7 and C20 state.
- 2026-12-21: limit of R3: it compares neighbouring periods only. With a time constant tau much longer than the period T, `settled` comes while the value is still about (last change)*tau/T from the final value. Document this in the rustdoc of `PatternReport`; LoHuWiKa#031 and LoHuWiKa#173 must not treat `settled` as the final value.
- 2026-12-21: invalid option values give exit 2 like every other option (`--jobs 0`: E1052, exit 2).
