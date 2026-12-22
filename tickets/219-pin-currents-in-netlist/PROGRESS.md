# 219 - Progress

- State: done, eval C1 to C12 passed, waits for its merge (after 085).
- Next step: merge `dev`, full run, merge.

## How it works

- `netlist/flatten.rs` and `parts/expand.rs` note for every node of an element the pin of the
  instance around it (`spice/src/pins.rs`). The import notes device and terminal per pin.
- `Circuit::probe_terminals` (`core/src/sim/circuit/pin_current.rs`) adds the sum of terminal
  currents as a column. Each current is the value at the last Newton guess plus slope times
  change, as in the last linear system. A 0 V source reads the same.

## Rejected

- 0 V source per pin, added by the import: changes the matrix, so the bytes of all columns (R3).
- Sum of the devices on the net of the pin: two pins on one net outside cannot be told apart.
- Device law at the solution: differs from the source by the rest of the Newton iteration.

## Tests

- `cargo test --release -p lohuwika-core -p lohuwika-spice -p lohuwika-cli -p lohuwika-cosim` (fast): no failures.
- `cargo test --release -p lohuwika-cli --test pin_current`: 11 passed.
