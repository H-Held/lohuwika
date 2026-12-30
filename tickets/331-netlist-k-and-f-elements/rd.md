# 331 - Netlists take `K` (coupled inductors) and `F` (current-controlled current source)

- Status: in-progress
- Difficulty: hard (netlist, both solvers)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/331-netlist-k-and-f-elements
- Merge into: dev
- Needs: none
- Related: 328, 178, 109
- Decision: [2026-12-25-331-basic-golden-k-line](../../decisions/closed/2026-12-25-331-basic-golden-k-line.md)
- Version impact: Y

## Goal

Crosstalk between traces and cables needs mutual inductance. Library parts have `coupling`, but netlists do not take the usual lines:

- `K1 La Lv 0.2`: `error: k1: coupled inductors are not supported`
- `F1 0 b Vs 2`: `error: f1: element type F is not supported by lohuwika run`

Today such netlists have to run in ngspice.

## Requirements

- R1: `Kname La Lb k` couples two inductors of the same level with `M = k * sqrt(La * Lb)` in `.tran` and `.ac`. The dot is at the first node.
- R2: `Fname n+ n- Vsense gain` works in `.tran`, `.ac` and `.op`.
- R3: The results agree with ngspice within 1 % (golden CSV with version and command in the header).
- R4: Netlists without these lines keep their bytes.

## Edge cases and errors

- `|k| > 1`, `k` not a number, unknown inductor, the same inductor twice: error with file, line and name, exit code 1.
- `F` with an unknown source: error with file, line and name, exit code 1.
- Inside of subcircuits, with `.param` and `.step`.
- More than two inductors in one `K` line: support or a clear error, decide.

## Affected areas

- `crates/lohuwika-spice/src/netlist/flatten.rs`, both solvers, the format description, documentation of the netlist format.

## Out of scope

- Saturation of coupled windings (328). `H` sources, unless they come for free.

## Decisions and assumptions

- 2026-12-25: codes of new errors are chosen by the ticket (assumed).
- 2026-12-30: decision B (Henry). Left: this one line in `golden_stderr` of `cli_binary.rs`, then merge.
