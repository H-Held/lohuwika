# 340 - Windows MCP state folder ACL - Eval

## Setup

GitHub Actions job `windows-latest` of the ticket branch; local Linux.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R2, R3 | positive | `cargo test --release -p lohuwika-mcp --test mcp_http` on Windows CI | all pass (5 failed before) |
| C2 | R2 | negative | state folder with an extra entry for another user that cannot be removed | server refuses to start with `unsafe state folder <path>: <n> access entries instead of 1` |
| C3 | R3 | positive | CI log of the fixed branch | next failing Windows binary has a ticket, or none fails |

## Required tests

- all tests of `lohuwika-mcp`.

## Done when

- All checks pass on Windows and Linux.
