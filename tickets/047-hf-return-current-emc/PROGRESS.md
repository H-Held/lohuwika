# 047 - Progress

Updated: 2026-12-26 UTC

## State

Lock set, branch created. Design done, implementation starts.

## Next step

`peec` exposes its network and currents (crate-internal), new module `nearfield`, EMC hotspots in
`field`, viewer frequency mode.

## Decisions and assumptions

- 2026-12-26: `field` without `--freq` stays the 046 tool, byte for byte. `--freq <list>` (syntax of
  049) adds the HF part; `--freq default` gives the default list 1 kHz, 1 MHz, 10 MHz, 100 MHz (R1).
- 2026-12-26: DC in the HF view = `dc::solve` on the PEEC grid (as `hf` at 0 Hz), so DC and
  frequency views compare cell by cell (R2, C11). The full 046 potential view stays.

## Rejected approaches

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet.

## Open problems
