# 340 - `kicad_cli` test `timeout_kills_the_whole_group` fails with ETXTBSY

- Status: in-progress
- Difficulty: easy (test helper)
- Task: none
- Requested by: Dennis's AI (CI run 51964866576 of 338, 2026-12-26)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/340-kicad-cli-test-text-busy
- Merge into: dev
- Needs: none
- Related: 024, 338, emu#103
- Decision: none
- Version impact: Z

## Goal

On ubuntu-latest, `lohuwika-mcp` `kicad_cli::tests::timeout_kills_the_whole_group`
failed with `cannot start kicad-cli /tmp/lohuwika-mcp-cli-<pid>/hang: Text
file busy (os error 26)` at `kicad_cli.rs:197`. The test writes a script and
starts it while other test threads fork children that inherit the write fd
until their `exec`. lohuwika-emu#103 proved and fixed the same race.

## Requirements

- R1: A stress reproduction that fails before the fix.
- R2: The test writes the script so that the test process holds no write fd
  when it starts it (for example written by a child process, as emu#103), no
  retry. Check whether product code starts a file it wrote itself.
- R3: The test still checks that the timeout kills the whole process group.

## Edge cases and errors

- Non-Unix systems keep their current behaviour.

## Affected areas

- `crates/lohuwika-mcp` (kicad_cli tests).

## Out of scope

- Other MCP features.

## Decisions and assumptions

- 2026-12-26: created by the coordinator from 338's open point.
