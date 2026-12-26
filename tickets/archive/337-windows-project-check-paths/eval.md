# 337 - Windows project check paths - Eval

## Setup

GitHub Actions jobs `ubuntu-latest`, `windows-latest` of the ticket branch; local Linux.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R3 | positive | `cargo test --release -p lohuwika-cli --test project_sidecar` on Windows CI | all pass (c8, c19, c20 twice were red before) |
| C2 | R2 | positive | `paths_with_a_space_in_the_messages`: clean project in a folder `a b` | `check-project: ok` |
| C3 | R2 | negative | same test, missing `pwl file=nosuch.csv` | exact line `<project as given>:7: error E0264: ...: measurement '<folder with />/nosuch.csv' not found or unreadable`; `--json` `project`, `file`, `message` the same |

## Required tests

- all tests of `lohuwika-cli`.

## Done when

- All checks pass on Windows and Linux.
