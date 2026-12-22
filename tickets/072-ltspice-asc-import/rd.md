# 072 - Import LTspice schematics (`.asc`)

- Status: in-progress
- Difficulty: hard (geometry to netlist, symbol pin tables, many edge cases)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/072-asc-import
- Merge into: dev
- Needs: none
- Related: INT-01 (KiCad import), studio#003
- Decision: none
- Version impact: Y

## Goal

Many users have LTspice circuits. Turn them into an LoHuWiKa netlist without
redrawing.

## Requirements

- R1: `lohuwika import asc <file.asc> [-o <file.cir>]`: reads `WIRE`, `FLAG`,
  `SYMBOL`, `SYMATTR`, `TEXT` (directives `!`), builds nets from wire
  geometry and pin positions, writes a netlist.
- R2: Built-in pin tables for the standard symbols `res`, `cap`, `ind`,
  `voltage`, `current`, `diode`, `zener`, `schottky`, `led`, `npn`, `pnp`,
  `nmos`, `pmos`, `bv`, `bi`, `e`, `g`, `f`, `h`, `sw`, with all four
  rotations and mirror (`R0`…`R270`, `M0`…`M270`).
- R3: Other symbols: if an `.asy` file lies next to the `.asc` or in
  `--symbols <dir>`, its pins are read from it.
- R4: Directives from `TEXT ... !` copied; directives LoHuWiKa does not run are
  kept as comments with note `* not supported by lohuwika: <line>`.
- R5: Net names from `FLAG`; ground `0`.
- R6: The produced netlist runs with `lohuwika run` for the test circuits.
  Encodings read: UTF-8, UTF-16LE, else Windows-1252 (assumed). Micro sign
  `µ` (U+00B5, also U+03BC) in values and directives is written as `u`.

## Edge cases and errors

- Symbol without pin table and without `.asy`: `error E1100: symbol '<name>' at (<x>, <y>): no pin data; put <name>.asy next to the file or use --symbols`, exit 1, no output file.
- Pin not on any wire end or other pin: warning `pin <ref>.<n> at (<x>, <y>) unconnected`.
- File not UTF-8, UTF-16LE or Windows-1252 (for example bytes undefined in
  Windows-1252 such as 0x81 in a non-UTF-8 file): `error E1101: <file>: unknown text encoding`, exit 1.
- Not an `.asc` (no `Version` line): `error E1102: <file>: not an LTspice schematic`, exit 1.
- Unknown orientation: `error E1103: <file> line <n>: unknown orientation '<o>'`, exit 1.

## Affected areas

- `crates/lohuwika-spice/src/` (new `asc/` module) or new crate, `crates/lohuwika-cli/` (`import asc`), docs `docs/api/import-asc.md`, `CHANGELOG.md`.

## Out of scope

- Shipping LTspice symbol or model files (licence of Analog Devices). Hierarchical sheets (later). Writing `.asc`.

## Decisions and assumptions

- 2026-12-09: Pin positions of standard symbols as own table of coordinates; no LTspice file is copied (assumed).
- 2026-12-09: Error range E1100–E1109 (assumed).
- 2026-12-21: LTspice files often contain `µ`, older ones in Windows-1252; the number parser takes ASCII suffixes only (`expr/number.rs`).
