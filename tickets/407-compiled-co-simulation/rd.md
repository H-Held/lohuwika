# 407 - Co-simulation on the compiled solver

- Status: draft
- Difficulty: expert (step control with exchange windows)
- Task: none
- Requested by: Henry (R5 of 364)
- Locked by: none
- Base: dev
- Branch: ticket/407-compiled-co-simulation
- Merge into: dev
- Needs: 364 merged (same files)
- Related: 163, 359, 364, 390
- Decision: [364](../../decisions/open/2026-12-31-364-co-simulation-bytes.md) (open: may the last digits change)
- Version impact: Y

## Goal

A run together with an emulator uses the compiled step between two exchanges. It runs on the general solver today; `--timing` says `fallback` "pin drivers".
On the board of `scripts/bench/long/` the solver takes about two thirds of the wall time (2 s simulated: 122 of 180 s).

## Requirements

- R1: Co-simulation uses the compiled solver between two exchanges.
- R2: The order of events with the emulator does not change.
- R3: The bytes of the output or the limits of 163 R3 against the general solver: as Henry decides.
- R4: Speed of `cosim_small` and `cosim_board` measured before and after, solver part named.

## Edge cases and errors

- Stop from outside and `--steady-stop` still work within one exchange window.
- An early stop goes back to the state before the window: the same rows as without the attempt.
- An emulator that stops in the middle of a window: same error as today.
- Pin drivers change source and resistance between two windows: no new plan for that.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/compiled/`, `crates/lohuwika-cosim/`, docs.

## Out of scope

- Faster emulators (lohuwika-emu).

## Decisions and assumptions

- 2026-12-31: taken out of 364, because only this part waits for the decision (WORKFLOW.md "Assume or ask Henry").
- 2026-12-31: the copies of the state per window are no goal: 2 % (`cosim_board`) and 9 % (`cosim_small`) of the solver time, measured with 0.05 s.
