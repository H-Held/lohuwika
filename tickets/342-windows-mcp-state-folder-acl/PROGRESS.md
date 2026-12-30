# 342 - Progress

Updated: 2026-12-30 10:00 UTC

## State

Cause (R1), from the diagnostic run 52192138527: the temp folder of the runner gives a new folder 3 explicit entries
(SYSTEM, Administrators, the user), without the mark `(I)` of inherited ones. `icacls /inheritance:r` removes only inherited
entries, `/grant:r` replaces only those of the user. So the count was right and the product was wrong.
Fix: `restrict` in `src/token.rs` calls `icacls /reset` and restricts again when more than one entry is left. The check stays.

## Next step

Windows CI of the branch, full run, merge.

## Decisions and assumptions

- 2026-12-28: security rule of the coordinator: never accept more entries or weaken the check;
  such a change needs a decision of Henry (decisions/open), ticket blocked, no merge.

- 2026-12-30: `/reset` only when the first try leaves other entries. Reason: it opens the path for a moment to those who have
  rights on the parent; no token is written before the check passes.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-mcp` (Linux) | 190 passed; 0 failed; 2 ignored |
| clippy for Linux and `x86_64-pc-windows-gnu` | clean |

## Test changes

None.

## Open problems
