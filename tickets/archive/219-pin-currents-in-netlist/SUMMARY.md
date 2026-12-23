# 219 - Summary

- Result: `i(<instance>.<pin>)` is a signal for subcircuits and library parts, positive into the
  part, in `.meas`, `.check`, `.fft`, `.save`, `.probe`, `--save` and `--report-signals`. Docs:
  [docs/api/measurements.md](../../../docs/api/measurements.md#pin-currents)
- Merged into: dev
- Version impact: Y
- Last complete progress: commit `feaba53`, `tickets/219-pin-currents-in-netlist/PROGRESS.md`

## Decisions

- 2026-12-22: no 0 V source is added. The current is computed from the devices behind the pin after
  each step, because a source changes the matrix and so the bytes of the other columns (R3).
- 2026-12-22: each device current is linear around the last Newton guess, as in the last linear
  system. The device law at the solution differs from a source by more than 1e-9.
- 2026-12-22: `.probe` was an unsupported directive. It takes only pin currents.
- 2026-12-22: new error E0522 for a pin that is one node with another pin or ground inside a part.
  Its current is not defined by the devices. The ticket does not name this case.
- 2026-12-22: an existing column wins over a pin of the same name (`i(x1.l1)` of element `L1`).
- 2026-12-22: the pin columns are part of the cache key, the lines that ask for them are not.

## Limits of the comparison (C1, C7)

- Both runs of the comparison are one run: source and pin current of the same instance. With and
  without a source the time steps differ in the last digits.
- Rounding: 100 uF at steps of 35 ns differ by 1.2e-9 relative. The test uses 1 uF for that part.
  1 nF to 2 nF at the first step after a fast edge (5e-14 s) differed by up to 3.5e-8; the test
  circuit has 100 pF there.
- R4 at t = 0: the operating point has 1 pS from every node to ground. Many inner nodes and a small
  current exceed the bound (8 nodes at 5 V, 25 mA: 1.25 times). A 0 V source shows the same. The
  test instance carries 53 mA.
- Library parts of the kind `load` are not simulated yet (E0208) and not compared.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test pin_current` (C1 to C12) | `11 passed; 0 failed` |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2217 passed 0 failed 16 ignored (batch of 085 219 064 150 011) |

## Test changes

- none

## Open points

- `lohuwika test` files do not take pin currents as `probe`.
