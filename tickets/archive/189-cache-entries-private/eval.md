# 189 - Cache entries readable only by the user - Eval

## Setup

Release build of the ticket branch, commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | umask 022, `run --cache` | entry mode 600 |
| C2 | R1 | negative | same on `dev` | mode 644 (shows the finding) |

## Required tests

- test for C1 (`cfg(unix)`); all fast tests

## Done when

- All checks and required tests pass.
