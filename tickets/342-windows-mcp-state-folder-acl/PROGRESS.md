# 342 - Progress

Updated: 2026-12-28 UTC

## State

Started. Documented rule (docs/api/mcp.md, token files): Windows state folder and token files
have inheritance removed and exactly one access entry, the current user's SID. `restrict` in
`src/token.rs` runs `icacls <path> /inheritance:r /grant:r *<sid>:<rights>` and counts `:(` in
the listing; on the CI runner the folder has 3.

## Next step

Diagnostic CI run on `ticket/342-windows-mcp-state-folder-acl--diag` (not merged): print the
`icacls` listing of the parent and of the folder before and after `restrict`.

## Decisions and assumptions

- 2026-12-28: security rule of the coordinator: never accept more entries or weaken the check;
  such a change needs a decision of Henry (decisions/open), ticket blocked, no merge.

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
