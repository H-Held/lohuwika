# 276 - Summary

- Result: `lohuwika comm check --json` with an own limit names the project file and the reason as `source`, and
  `verified` is `false`. Docs: [comm-tolerance.md](../../../docs/api/comm-tolerance.md#command-lohuwika-comm-check).
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/276-comm-json-override-source/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `source` is `project file (reason: <reason>)` | same text as the normal output |
| 2026-12-23 | no further notice for an own limit | it already has its own notice |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test comm` (C1, C2) | 14 passed; 0 failed |
| the same without the fix | `c5_override_with_reason_and_notice` fails, as wanted |
| clippy, whole workspace | clean |
| full local run after the merge of `dev` | 2611 passed 0 failed 17 ignored (batch of 271 276 272 268 274) |

## Test changes

None. `c5_override_with_reason_and_notice` has further checks; the old ones are unchanged.

## Not verified, open points

- None.
