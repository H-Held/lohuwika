# 300 - Bug: `lohuwika robust` runs a transient for `.ac` and `.dc` netlists

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/300-robust-ac-dc-netlist
- Merge into: dev
- Needs: none
- Related: 064, 065, 298
- Decision: none
- Version impact: Z

## Goal

`lohuwika robust` runs a transient for a netlist with `.ac` or `.dc` and evaluates `.meas ac` and `.meas dc` on it. The
result is silently wrong: a netlist that fails in `run` with exit 3 passes in `robust` with exit 0.

## Requirements

- R1: `robust` runs the analysis of the netlist, or refuses it with a stable code and a text that says which analysis it needs. It never evaluates a measurement on another analysis.
- R2: Netlists with `.tran` keep their results.
- R3: `docs/api/robust.md` says which analyses work.

## Edge cases and errors

- Netlist without any analysis.
- `--json`.

## Affected areas

- `crates/lohuwika-cli/src/robust_cmd.rs`, `docs/api/robust.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B1 of the cleanup 298, inputs in its report `docs/reviews/2026-12-23-298-cleanup.md`, "How to show the bugs".
