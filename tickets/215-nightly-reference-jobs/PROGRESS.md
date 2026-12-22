# 215 - Progress

Updated: 2026-12-22

## State

Jobs, input lists, docs done. Eval run on a temporary branch done (run 51015821855).

## Next step

CI green on the ticket branch, then merge.

## Decisions and assumptions

- 2026-12-22: `759ab38` still names the targets `mspice_*`: own script `scripts/cpp-reference.sh`.
- 2026-12-22: `meas/rc.cir` left out, reason assumed: compiled solver of 162.

## Tests

| Command | Result (summary line) |
|---|---|
| both differential tests against `759ab38` | `4 passed`, `3 passed`; 0 differences |

## Test changes

TC-215-1.

## Open problems

- Temporary root job in CI failed, log not readable without login. Check proven locally with `unshare -r`.
