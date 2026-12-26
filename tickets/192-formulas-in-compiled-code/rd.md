# 192 - Formulas in the compiled code

- Status: in-progress
- Difficulty: expert (machine code for compare, select, `sqrt`, calls into `lohuwika-math`, derivatives)
- Task: none
- Requested by: Henry (2026-12-18, R4 of 163 as own ticket)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/192-formulas-in-compiled-code
- Merge into: dev
- Needs: none (163 done)
- Related: 162, 163
- Decision: [163: formulas in the compiled code](../../decisions/closed/2026-12-18-163-formulas-in-compiled-code.md) (closed: A)
- Version impact: Y (new public API in `lohuwika-core`)

## Goal

Behavioural sources (B sources, comparators, timers of the library) are evaluated one by one
in the interpreter today, up to 55 % of a step in `filt_l3` and the timer circuits. Their
formulas go into the machine code or the SIMD loops of the compiled solver.

## Requirements

- R1 (163 R4): Simple formulas (`+ - * /`, `min`, `max`, `if`, `exp`, `ln`, `sqrt`, `abs`)
  are part of the machine code or of the SIMD loops. Same bits as the interpreter.
- R2: As decided (option A): `expr/tape.rs` and `eval.rs` (tape, opcodes, `evaluate`) move
  from `lohuwika-spice` to `lohuwika-core`. New `Circuit::behavioural_current_tape` and
  `behavioural_voltage_tape`; the closure API stays. `lohuwika-spice` passes the tape.
- R3: Formulas with other functions stay in the interpreter (fallback with reason, as 163 R2).
- R4: `filt_l3` and `timer_l1`: at least 1.3 times faster `solve_s` than `dev` (one core,
  median of 5). (assumed; Henry may change the number)

## Edge cases and errors

- Division by zero, `ln` of 0 or a negative value, `sqrt` of a negative value: same result
  (bits) or same error text as the interpreter.
- `if` with NaN condition: as the interpreter.

## Affected areas

- `crates/lohuwika-spice/src/expr/` (tape, eval move), `crates/lohuwika-core` (new module,
  `Circuit`), `crates/lohuwika-core/src/sim/circuit/compiled/`, `docs/api/`, `CHANGELOG.md`.

## Out of scope

- Parser and expression tree (stay in `lohuwika-spice`).
- New functions in formulas.

## Decisions and assumptions

- 2026-12-18, Henry: option A, R4 of 163 as this ticket.
- R4 number assumed from the 55 % share (163 decision); confirm with Henry.
- 2026-12-26, dennisclaude1: R4 for `timer_l1` moved to 333 (formulas only about 19 % of its
  `solve_s`: at most 1.23 times); [decision](../../decisions/open/2026-12-26-192-timer-l1-speed.md)
  open. `filt_l3` reaches 1.40 times.
