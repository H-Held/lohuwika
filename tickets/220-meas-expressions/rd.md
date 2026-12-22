# 220 - `.meas` on expressions (power, energy)

- Status: in-progress
- Difficulty: medium (expression of signals per time point, reuse of spice_expr)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/220-meas-expressions
- Merge into: dev
- Needs: none
- Related: 219 (pin currents)
- Decision: none
- Version impact: Y

## Goal

`.meas` takes only one signal. Loss energy ∫ v·i dt needs post-processing in
Python today. Allow an expression of signals in every `.meas` function. Source: gap list of the Lichtmodul v1.3 part library (Henry, 2026-12-21), item L17.

## Requirements

- R1: `.meas tran <name> <func> {<expression>} [from] [to]` with `func` in
  `max min avg rms pp integ find`; expression of `v(..)`, `i(..)`, numbers,
  `+ - * / ^ abs sqrt`.
- R2: `integ {v(a,b)*i(v1)}` equals the trapezoidal integral of the product of
  the signals at the accepted time points, ≤ 1e-12 relative (compare with the
  unrounded result in Rust; the CSV has only 10 significant digits).
- R3: Plain signal syntax unchanged (old `.meas` lines give the same output bytes).
- R4: `docs/api/measurements.md` updated with a power/energy example.

## Edge cases and errors

- Unknown signal in expression: existing unknown-signal error of `.meas` with the name.
- Division by zero at a time point: `E0530` `.meas <name>: division by zero at t=<s>`, exit 1.
- Syntax error: existing expression error code of `lohuwika-spice` with column.

## Affected areas

- `crates/lohuwika-cli/` (measure), `crates/lohuwika-spice/` (expression), `docs/api/measurements.md`

## Out of scope

- `.meas ac`, `.meas dc`.

## Decisions and assumptions

- 2026-12-21: exit 1, not 2: `lohuwika --help` defines 1 = netlist or simulation error, 2 = invalid command line.
- 2026-12-21: braces `{}` mark the expression, like `.param` (assumed).
- 2026-12-21: code E0530 free on 2026-12-21 (assumed).
- 2026-12-21: 1e-12 against a CSV with 10 significant digits (`csv.rs`) was impossible; same tolerance, unrounded values.
