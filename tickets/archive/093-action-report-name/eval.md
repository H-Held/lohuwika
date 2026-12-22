# 093 - Action: report name of a netlist without extension in a dotted directory - Eval

## Setup

`cargo build --release --locked`.

## Checks

| # | Req | Kind | Step | Pass when |
|---|---|---|---|---|
| C1 | R1 | positive | self-test: netlist `a.b/net` (no extension) | reports `net.csv`, `net.xml`, `net.json` |
| C2 | R1 | positive | self-test: `x/rc.v2.cir` | reports `rc.v2.*` |
| C3 | R3 | negative | self-test: `a.b/net` and `a.b/other` | no `two netlists named` error, both run |
| C4 | R3 | negative | self-test: `d1/rc.cir` and `d2/rc.cir` | exit 1, `two netlists named 'rc'` (unchanged) |
| C5 | R2 | positive | self-test: `x/.cir` | report name `.cir` |
| C6 | R1, R2 | negative | self-test C1 to C5 on the action before the fix | C1 fails |

## Required tests

- `all`

## Done when

- All checks pass, all existing tests unchanged and green.
