# 375 - Eval

## Setup

Unix. Fake KiCad and fake programs as in `crates/lohuwika-mcp/tests/`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | SIGINT while `lohuwika import` of `sim_run` waits | exit 130, the import is gone, temporary folder empty |
| C2 | R1, R2 | positive | SIGINT while `kicad-cli` of `run_erc` waits with a child of its own | exit 130, both are gone, temporary folder empty |
| C3 | R1 | negative | end the programs when one has ended already | it is not killed, its result stays |
| C4 | R3 | negative | same tools without SIGINT | same answers as before |
| C5 | R1, R2 | negative | C1 and C2 with the code before the fix | both fail |

## Required tests

- all

## Done when

- All checks and required tests pass.
