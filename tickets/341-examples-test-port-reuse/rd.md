# 341 - `lohuwika-cli` `tests/examples.rs` releases a port and binds it again

- Status: in-progress
- Difficulty: easy (test port handling)
- Task: none
- Requested by: Dennis's AI (found by 338, 2026-12-26)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/341-examples-test-port-reuse
- Merge into: dev
- Needs: none
- Related: 338
- Decision: none
- Version impact: Z

## Goal

`crates/lohuwika-cli/tests/examples.rs` (about line 83) picks a free port,
releases it and lets another socket bind it later: the same race that 338
proved and fixed in `mcp_http` (another socket on the machine can take the
port in the gap). It has not failed yet.

## Requirements

- R1: A stress reproduction as in 338 (own network namespace, small port
  range), or the recorded reason why it cannot be reproduced.
- R2: Bind once and hand over the bound socket or its port, no retry. If the
  product needs a port option for that, say so instead of changing it here.
- R3: The test checks the same as before.

## Affected areas

- `crates/lohuwika-cli/tests/examples.rs`.

## Out of scope

- Product code.

## Decisions and assumptions

- 2026-12-26: created by the coordinator from 338's open point.
