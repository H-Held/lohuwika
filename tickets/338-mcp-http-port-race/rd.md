# 338 - `mcp_http` test c2 fails with `AddrInUse` (port race)

- Status: in-progress
- Difficulty: easy (test port handling)
- Task: INT-10
- Requested by: Dennis's AI (CI run 51959208579 of 336, 2026-12-26)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/338-mcp-http-port-race
- Merge into: dev
- Needs: none
- Related: 021, 336
- Decision: none
- Version impact: Z

## Goal

`lohuwika-mcp --test mcp_http`, `c2_other_addresses_are_refused_before_any_socket`,
failed on ubuntu-latest with `AddrInUse` at `mcp_http.rs:197` on a branch that
did not touch `lohuwika-mcp`. It passed in the run before and in a local full
run. A test that picks a port and binds it later races with other tests.

## Requirements

- R1: Find the race (which port, who else binds it) and prove it (a stress
  loop that fails before the fix).
- R2: Fix it deterministically (for example bind port 0 and read the port, or
  hand over the bound listener), no retry that hides a product bug. If the
  product has the same race, say so.
- R3: The test still checks that other addresses are refused before any
  socket is opened.

## Edge cases and errors

- Tests in parallel threads and parallel test binaries.

## Affected areas

- `crates/lohuwika-mcp` tests, maybe the server start code.

## Out of scope

- Other MCP features.

## Decisions and assumptions

- 2026-12-26: created by the coordinator from 336's open point.
