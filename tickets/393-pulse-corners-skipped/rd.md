# 393 - Corners of single pulses are skipped, pulses too small without a warning

- Status: in-progress
- Difficulty: medium (small fix, results of runs with large steps change)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/393-pulse-corners-skipped
- Merge into: dev
- Needs: none
- Related: 392, 389
- Decision: none
- Version impact: none

## Goal

A periodic pulse source has the right pulses in every period, for every largest step. Today `Waveform::next_event` skips all corners of the next pulse when `(t - delay) / period` at a period end rounds to just below a whole number: `floor` gives the old period, every corner is within the tolerance, and `start + 2.0 * period` is returned. If the largest step does not limit the run, it steps over the edges.

Measured: `V1 a 0 PULSE(0 1 1m 0.1u 0.1u 0.9u 10u)`, `R1 a 0 1k`, `.tran 20u 6m`: 190 of 500 pulses have a wrong area (smallest 0.64 instead of 1.00 uVs), the mean value of v(a) from 1 ms to 6 ms is 0.0916 V instead of 0.1 V. With `.tran 1u 6m 0 5u` also 190 pulses, 0.0936 V. With `.tran 1u 6m` no pulse is wrong. No warning, exit 0.

## Requirements

- R1: `next_event(t)` of an endless pulse gives the first corner after `t`, for every period and delay, also at a period end.
- R2: In the netlist above every pulse has the area 1.00 uVs within 1e-6 relative, for `.tran 20u 6m` and `.tran 1u 6m 0 5u`, with the compiled and the general solver.
- R3: `docs/api/` and the changelog say which runs change: periodic pulses with a largest step above the pulse width.

## Edge cases and errors

- A limited number of pulses (`cycles`): the last pulse is complete, after it there is no corner.
- `rise`, `on` or `fall` of 0: corners at the same time count once.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/waveform.rs`: `next_event`; look for the same pattern in `special` sources.

## Out of scope

- The largest step itself and the step control.

## Decisions and assumptions

- 2026-12-31: found by the review of the unit tests of LoHuWiKa#392. Not fixed there, because a fix changes behaviour.
- 2026-12-31: confirmed with the program `lohuwika run` (netlist above) and by reading the source.
- 2026-12-31: the C++ reference probably has the same fault (assumed, not checked). Golden files that change need the rules of docs/TESTING.md.
