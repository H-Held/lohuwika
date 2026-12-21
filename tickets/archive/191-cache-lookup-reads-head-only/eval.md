# 191 - Cache: compare the key from the head of a file, not from every block - Eval

## Setup

Release build of the ticket branch, commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R2 | positive | 1 GB entry, `--cache` miss with changed line | time below 10 % of today's (R1 numbers) |
| C2 | R3 | negative | entry with one damaged block, `--cache` | W1460, simulated again, as `dev` |

## Required tests

- `crates/lohuwika-cli/tests/cache.rs` all; all fast tests

## Done when

- All checks and required tests pass.
