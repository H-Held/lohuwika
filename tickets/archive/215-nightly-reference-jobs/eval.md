# 215 - Nightly reference jobs and CI check for silent skips - Eval

## Setup

Fork or branch with Actions enabled; run `nightly.yml` by `workflow_dispatch`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | dispatch `nightly.yml` | both differential tests run (not ignored count 0) and pass; log shows commit `759ab38` |
| C2 | R1 | negative | temp branch: C++ build step with wrong commit id | job fails, no test step green |
| C3 | R2 | positive | same run | `kicad_drc` 4 tests run and pass |
| C4 | R2 | negative | read `nightly.yml` | no `paths:` filter |
| C5 | R3 | positive | `rust.yml` run on Linux as runner user | step passes, no skip line |
| C6 | R3 | negative | temp branch: run step as root (`sudo -E cargo test ...`) | step fails with `silent skip in CI: ` |
| C7 | R4 | positive | `docs/TESTING.md` | section with jobs and rule |
| C8 | R4 | negative | doc link test with broken link in temp copy | fails |
| C9 | R1 | positive | read the input lists, run both tests | at least 30 netlists listed, every listed file exists, every left-out netlist has a reason |
| C10 | R1 | negative | temp copy: add a netlist with `.step` (newer than `759ab38`) to the list | differential test fails |

## Required tests

- All fast tests.

## Done when

- All checks pass, links to the green dispatch run in `SUMMARY.md`.
