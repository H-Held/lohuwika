# 331 - Progress

Updated: 2026-12-25 22:40 UTC

## State

Started. Core already has `Circuit::couple` (LoHuWiKa#287) and current controls `#I<n>` of
behavioural sources; the work is in the netlist flattener and the importer.

## Next step

K and F in `flatten.rs` and `import/elements.rs`, new error codes, tests, ngspice reference
tables.

## Decisions and assumptions

- 2026-12-25: K and F are mapped after all other elements of the netlist, so lines may name
  inductors and sources defined later (as ngspice) and netlists without K or F keep the device
  order (R4).

## Tests

| Command | Result (summary line) |
|---|---|

## Test changes

None yet.

## Open problems

- `engine-golden/cli/basic.stderr` (protected) holds `basic.cir:25: error: k1: coupled inductors
  are not supported`. With R1 this line goes away.
