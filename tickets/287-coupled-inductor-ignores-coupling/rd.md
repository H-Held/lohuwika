# 287 - Bug: `generic_inductor_coupled` ignores `coupling` in a netlist

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/287-coupled-inductor-ignores-coupling
- Merge into: dev
- Needs: none
- Related: 065, 109
- Decision: none
- Version impact: Z

## Goal

A netlist with `X1 a 0 b 0 generic_inductor_coupled` and a sine at winding 1 gives 0 V at winding 2. Exit code 0, no
message. The part has `coupling = -0.6` in `[inductor]`, but the engine gets two separate inductors. The result is wrong
in `.tran`, `.dc`, `.op` and `.ac`.

## Requirements

- R1: The windings of a part with `construction = "coupled"` are coupled with `k = coupling`, in every analysis. The sign follows the dots: pin 1 of each winding.
- R2: The way from the part file to the coupling is documented in `library/SPEC.md`. No new required key: parts that load today still load.
- R3: A part with `coupling` whose model does not give two inductors to couple is refused by `lohuwika-libcheck` and `run` with file and line. It is never ignored without a message.

## Edge cases and errors

- Feature `dcr` off: still coupled.
- Two instances in one netlist, and an instance in a subcircuit: each is coupled only with itself.
- `coupling = 0`: allowed, no coupling.

## Affected areas

- `crates/lohuwika-spice/src/parts/`, `crates/lohuwika-libformat/src/part/inductor.rs`, `library/parts/generic_inductor_coupled.toml`, `library/SPEC.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by 065, reproduced on its branch: `.meas tran vb max v(b)` gives 0 with 1 V, 100 kHz at winding 1 and 1 kOhm at winding 2.
