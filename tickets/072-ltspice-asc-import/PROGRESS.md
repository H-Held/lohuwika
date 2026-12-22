# 072 - Progress

Updated: 2026-12-22 21:10 UTC

## State

Done: module `asc` in `lohuwika-spice`, `lohuwika import asc`, tests, docs. The branch contains 041 and with it 018 and 033.

## Next step

Merge after 041.

## Decisions and assumptions

- 2026-12-22: pin positions compared in two public symbol sets (same for all 20 symbols except `sw`, seen in both by hand); only the numbers are used.
- 2026-12-22: `M90` is (y, x), `M270` is (-y, -x). 355 public schematics: 48 of 56 pins hit a wire with this rule, 0 with mirror at the other axis.
- 2026-12-22: without `-o` the netlist goes to standard output, so no file is overwritten by surprise.
- 2026-12-22: a `.asy` file wins over the built-in table, as in LTspice.
- 2026-12-22: further codes E1104 (read, write), E1105 (hierarchical sheet), E1106 (invalid line).
- 2026-12-22: forms only LTspice knows are translated (`.tran 10m`, `4K7`, `SINE`, `.meas` without `tran`), else common files would not run.
- 2026-12-22: `PULSE` edge of 0 s becomes a tenth of the shorter level (assumed), with a warning.

## Tests

| Command | Result (summary line) |
|---|---|
| fast tests of spice and cli | 1203 passed, 0 failed |
| 355 public schematics (not in the repository) | 151 imported, 204 E1100 (no `.asy`), no crash; 29 taken by `run`, 27 run to the end |

## Open problems

- Two rectifiers with inductor and default diodes stop with a Newton failure: ticket 252.
