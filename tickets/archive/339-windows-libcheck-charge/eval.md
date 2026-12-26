# 339 - Windows libcheck charge - Eval

## Setup

GitHub Actions jobs `ubuntu-latest`, `windows-latest` of the ticket branch; local Linux.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1, R2 | positive | `lohuwika-libcheck --test charge` on Windows CI | 7 passed (4 failed before) |
| C2 | R2 | negative | same tests: E0501, E0082, E0004 cases | exact codes, places and texts still asserted; Linux unchanged |
| C3 | R3 | positive | CI log of the fixed branch | next failing Windows binary has a ticket, or none fails |

## Required tests

- all tests of `lohuwika-libcheck`.

## Done when

- All checks pass on Windows and Linux.
