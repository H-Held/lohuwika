# 200 - Shooting: perturbed periods in parallel

- Status: blocked
- Difficulty: hard (needs the shooting of 030)
- Task: none
- Requested by: Dennis (2026-12-18, performance order: resources, recording, parallel runs)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/200-shooting-parallel-periods
- Merge into: dev
- Needs: 030
- Related: 030, 173, 062
- Decision: [open](../../decisions/open/2026-12-23-200-speed-up-8-cores.md)
- Version impact: Z

## Goal

Shooting (030) needs the monodromy matrix: N periods with perturbed start values,
independent of each other. They can run on the workers of 062, one core each.

## Requirements

- R1: The perturbed periods of one shooting iteration run on `--jobs` workers; result bits equal to one worker.
- R2: The base period runs on the pool too. Speed-up of the shooting phase at least 0.6 x workers for N >= 16 and workers <= N/2 (assumed).

## Edge cases and errors

- N+1 periods (base and N perturbed) smaller than the workers: N+1 workers.

## Affected areas

- shooting code of 030, `step_cmd.rs` runner.

## Out of scope

- GPU batch (see decision 201).

## Decisions and assumptions

- 2026-12-18: from the performance order (Dennis).
- 2026-12-21: with N = 8, 8 workers and a serial base period the limit is 9/2 = 4.5 < 4.8. With the base period in the pool and N = 16: 17/3 = 5.7 >= 4.8.
