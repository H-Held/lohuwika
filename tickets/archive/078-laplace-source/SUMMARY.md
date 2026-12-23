# 078 - Summary

- Result: `E` and `G` take `laplace=<H(s)>` up to order 20, with one delay factor `exp(-s*T)`.
  Docs: [laplace.md](../../../docs/api/laplace.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/078-laplace-source/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | the states are nodes `<name>#1`, ... with a capacitor and controlled sources | same integration method and error control as the circuit, no second solver |
| 2026-12-22 | the delay is a new source of the engine, `Circuit::delayed_voltage` | needs the past of its input; the step limit follows the points and kinks of the past, so no pulse is stepped over |
| 2026-12-22 | a circuit with a delay runs on the general solver | the compiled solver has no memory |
| 2026-12-22 | the form without input nets is refused | the ticket asks for it only if LTspice has it; C17 wants an error |
| 2026-12-22 | `s` wins over a parameter `s` | it is the variable |
| 2026-12-22 | new code E1124: coefficients out of the number range | not in the ticket; else the run would fail without a reason |
| 2026-12-22 | pole at 0: accepted, H(0) is not checked | an integrator in a closed loop is a normal use |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test laplace` (C1 to C7, C9 to C17) | 9 passed; 0 failed |
| `cargo test --release -p lohuwika-core --test delayed_voltage` | 5 passed; 0 failed |
| unit tests `import::laplace` and `circuit::delay` | 6 passed; 0 failed |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2327 passed 0 failed 16 ignored (batch of 018 033 041 072 078) |

## Test changes

None.

## Open points

- C8 (`.ac`) not run: LoHuWiKa#065 is not merged. 065 must handle the delay source.
- The operating point of an integrator with a DC input is a huge number without a message.
- Not compared with LTspice (not installed here).
