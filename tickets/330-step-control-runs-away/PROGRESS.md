# 330 - Progress

Updated: 2026-12-25 22:27 UTC

## State

Reproduced on dev 2300731c: `bak1` 4.43391e+07 V, `bakm` 1.99969e+10 V, exit 0. Both solvers
(`.options method=gear` uses the general one: 2.79e9 V). Wrong already at the first step
(t = 1.25e-10 s: `v(bak)` -2.7e9 V, `v(sc)` 0 V). `rs=0 cjo=0`: 3.680 V, 4.8 V. `--fixed-step`: 3.669 V, 4.8 V.

## Next step

Find why the first step converges to a wrong point.

## Decisions and assumptions

## Rejected approaches

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None.

## Open problems
