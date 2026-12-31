# 375 - Bug: Ctrl+C ends `lohuwika-mcp`, but not the import or `kicad-cli`; the temporary folder stays

- Status: in-progress
- Difficulty: medium (end of the server while another thread waits for a program)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#374)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/375-mcp-ctrl-c-leftovers
- Merge into: dev
- Needs: none
- Related: 024, 025, 023, 374
- Decision: none
- Version impact: Z

## Goal

Ctrl+C during `sim_run` while `lohuwika import kicad` runs: the server ends with 130, the import runs on, and its folder `lohuwika-mcp-sim-*` with the netlist stays (reproduced on 2026-12-31, finding 025-1). [mcp.md](../../docs/api/mcp.md) says that nothing stays. `run_drc`, `run_erc` and the layout tools use the same kind of folder; it holds a copy of the board. `kicad-cli` has a process group of its own, so Ctrl+C in the terminal does not reach it.

## Requirements

- R1: After Ctrl+C no program that the server started for a tool runs on: `lohuwika import`, `kicad-cli` with its children, simulations as before.
- R2: After Ctrl+C no private temporary folder of the server is left.
- R3: Exit code 130 and the removal of the token files stay as they are. A call that is not stopped gives the same answers as before.
- Positive and negative test for every requirement.

## Edge cases and errors

- A program that has ended already: nothing is killed. Its process id may belong to another program.

## Affected areas

- `crates/lohuwika-mcp/src/` `sim.rs`, `checks.rs`, `kicad_cli.rs`, `cli.rs`, tests, `docs/api/mcp.md`, `CHANGELOG.md`.

## Out of scope

- A server that is killed (SIGKILL) or crashes.

## Decisions and assumptions

- 2026-12-31: created by cleanup 374.
