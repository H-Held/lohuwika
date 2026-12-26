# 192 - Progress

Updated: 2026-12-26 01:30 UTC

## State

- R2 done: tape types (`Tape`, `OpCode`, `Instr`, `ControlKind`, `ControlRef`,
  `TapeCurve`, `TAPE_MAX_*`), `evaluate`, `ExprScalar` and the tape closures (`value`,
  `gradient`, `wide_gradient`) are in `lohuwika_core::expr`. The compiler (`compile`) stays
  in `lohuwika-spice`, which re-exports the moved names (no change for its users).
  `Circuit::behavioural_current_tape` / `behavioural_voltage_tape` check the tape
  (`Tape::check`), build value, gradient and small-signal gradient, add the breakpoints and
  keep the tape on the device. Spice B/E/G sources and part sources use them.
- R1: `compiled/formula.rs`. Every tape formula with 1 to 8 controls is translated into
  operations on fixed places; formulas with the same code form a group and run as
  structure-of-arrays loops (value and derivatives in rows, AVX2 dispatch as `devices.rs`).
  Each operation does what `evaluate::<Dual<K>>` does, in the same order. Unit test: every
  opcode, 13 edge values (0, -0, inf, NaN, overflow), per-lane constants, AVX2 and base: same
  bits as the interpreter, also in the matrix slots.
- R3: interpreter fallback per formula with reason in `SimResult::interpreted` and the
  new `--timing` key `interpreted`: `curve in a formula`, `formula with more than 8
  controls`, `formula from a closure`, `LOHUWIKA_FORMULAS=interpreter` (env for tests).

## Next step

C1 / C6 on `filt_l3`, `timer_l1`; integration tests (C1, C2, C4, C5); docs, changelog.

## Decisions and assumptions

- 2026-12-26: SIMD loops, not machine code (R1 allows both). Reason: the formulas need
  calls into `lohuwika-math`; loops in Rust call the same functions, so the bits stay the
  same on every system without a second encoder.
- 2026-12-26: more than the R1 list runs in the loops (`tanh`, `sin`, `pow`, ... all opcodes
  except curves). Reason: `filt_l3` and `timer_l1` use `tanh` and `sin`; R4 is not reachable
  with the R1 list. Same-bit rule holds for each (unit test).
- 2026-12-26: R3 / C5 deviation: an interpreted formula does not send the whole run to the
  general solver. It stays in the interpreter inside the compiled solver (as on `dev`), and
  `--timing` names it in the new key `interpreted`, not in `fallback` (`fallback` means "the
  general solver did the run"; fast mode and the period cache read it). C5 checks: key names
  it, CSV the same as with all formulas interpreted, and within 163 R3 of the general solver.
- 2026-12-26: `lohuwika-spice/src/import/behaviour.rs` re-exports only `value`. Ticket 216
  (`parts/build.rs` `charge`) uses `behaviour::gradient` / `wide_gradient`: after merging dev
  it takes them from `lohuwika_core::expr` or calls the tape API.

## Rejected approaches

- Machine code for formulas: see decisions.
- Whole-run fallback for formulas with other functions: slower than `dev` for those circuits.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test -p lohuwika-core --lib formula` | 2 passed |
| C3: Div derivative `(d - q d') inv` changed to `d inv - q d' inv` in a temporary copy | unit test fails at `x0 x1 /` `[1.0, -0.0]` |

## Test changes

None.

## Open problems
