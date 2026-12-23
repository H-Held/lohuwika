# 072 - Summary

- Result: `lohuwika import asc` turns an LTspice schematic into a netlist: standard symbols in all eight
  orientations, `.asy` files, net names, directives. Lines LoHuWiKa does not run stay as comments.
  Docs: [import-asc.md](../../../docs/api/import-asc.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/072-ltspice-asc-import/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | pin positions as own table of numbers, compared in two public symbol sets | no LTspice file is copied |
| 2026-12-22 | `M90` is (y, x), `M270` is (-y, -x) | in 355 public schematics 48 of 56 pins hit a wire with this rule, 0 with the other mirror axis |
| 2026-12-22 | without `-o` the netlist goes to standard output; `-o x.asc` is refused | no file is lost by surprise |
| 2026-12-22 | a `.asy` file wins over the built-in table | as in LTspice |
| 2026-12-22 | codes E1104 (read, write), E1105 (hierarchical sheet), E1106 (invalid line) | not in the ticket, needed |
| 2026-12-22 | LTspice forms are translated (`.tran 10m`, `4K7`, `SINE`, `Rser`, `.meas` without `tran`) | R6; `4K7` would silently be 4k |
| 2026-12-22 | `PULSE` edge of 0 s becomes a tenth of the shorter level (assumed), with a warning | the print step as edge can be longer than the pulse |
| 2026-12-22 | the import says when `lohuwika run` would refuse the netlist | usual case: missing `.model` |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test import_asc` (C1 to C15) | 16 passed; 0 failed |
| `cargo test --release -p lohuwika-spice --lib asc` | 7 passed; 0 failed |
| 355 public schematics (not in the repository) | 151 imported, 204 E1100 (no `.asy`), no crash; `run` takes 29, 27 run to the end |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2327 passed 0 failed 16 ignored (batch of 018 033 041 072 078) |

## Test changes

None.

## Open points

- Not compared with a netlist written by LTspice itself (not installed here).
- `find ... when ...`, `.func`, `F`, `H` and `K` do not run in LoHuWiKa yet.
- Newton failure of two rectifiers: ticket 252.
