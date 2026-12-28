# 343 - Windows MCP footprint path - Eval

## Setup

GitHub Actions job `windows-latest` of the ticket branch; local Linux.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R2 | positive | `cargo test --release -p lohuwika-mcp --lib` on Windows CI | all pass (1 failed before) |
| C2 | R1, R2 | negative | footprint missing in a project library on Windows | exact `no file <path>` text as R1 decides |
| C3 | R3 | positive | CI log of the fixed branch | next failing Windows binary has a ticket, or none fails |

## Required tests

- all tests of `lohuwika-mcp`.

## Done when

- All checks pass on Windows and Linux.
