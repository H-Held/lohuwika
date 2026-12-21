# 201 - GPU: many runs of one small circuit at once

- Status: paused
- Difficulty: expert (new dependency, new platform code)
- Task: none
- Requested by: Dennis (2026-12-18, performance order: resources, recording, parallel runs)
- Locked by: none
- Base: dev
- Branch: ticket/201-gpu-batch-runs
- Merge into: dev
- Needs: none
- Related: 063, 112, 198
- Decision: [GPU batching](../../decisions/closed/2026-12-18-201-gpu-batching.md) (closed: no GPU for now)
- Version impact: Y

## Goal

Thousands of Monte Carlo or sweep runs of the same small circuit could run in one GPU
kernel (one warp per circuit). A single transient run stays on the CPU (PCIe and launch
time are larger than its work). Very large linear nets (power grids) could use a sparse
GPU solver.

## Requirements

- R1: (to be set when GPU work is decided) `--mc`/`.step` with `--gpu`: results equal to the CPU within a documented limit, or bit for bit if the decision asks for it.

## Edge cases and errors

- No GPU: `--gpu` gives an error, no fallback without notice.

## Affected areas

- new crate, build, CI.

## Out of scope

- Single runs.

## Decisions and assumptions

- 2026-12-18: decision 201 asked (dependency, bit equality, which GPU API).
- 2026-12-21: Henry answered A: no GPU for now. Stays `paused`; first 198 and 199 on the CPU.
