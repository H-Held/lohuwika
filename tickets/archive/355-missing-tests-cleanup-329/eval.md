# 355 - Tests: missing tests found by cleanup 329 (engine, CLI, library, route, KiCad import) - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | `git grep` of every listed message in `crates/*/tests` | a hit per message, or a reason in SUMMARY.md |
| C2 | R2 | negative | `git diff` on existing tests | only additions |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
