# 351 - Security: lohuwika-mcp trusts KiCad sockets in `/tmp/kicad` by a stat before connect, and takes `lib_id` path parts - Eval

## Setup

Commands from `docs/TESTING.md`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | negative | a socket of another uid (fake server under another user, or a unit test of the peer check) | refused, no token sent |
| C2 | R2 | negative | `pcb_place_footprint` with `Lib:../../x` | the fixed error, no path in the text |
| C3 | R3 | positive | existing mcp tests | pass unchanged |

## Required tests

- The new tests of this ticket and the tests of the affected crates.

## Done when

- All checks and required tests pass.
