# 188 - Cache key misses part library dependencies outside the `--library` folder - Eval

## Setup

Release build of the ticket branch, commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | `run --cache --library app x.cir` with a part from the dependency, change its value, run again | miss (`cache: miss, changed: ...`), new values |
| C2 | R1 | positive | same without change | hit |
| C3 | R2 | negative | library folder with a link to its parent, `--cache` | no crash; key built or error with the folder |

## Required tests

- tests for C1 to C3 in `crates/lohuwika-cli/tests/cache.rs`; all fast tests

## Done when

- All checks and required tests pass.
