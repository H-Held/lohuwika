# 064 - Progress

- State: done, eval C1 to C12 passed; C13 only with LoHuWiKa#218. Waits for its merge (after 219).
- Next step: merge `dev`, full run, merge.

## How it works

- `spice/src/import/sweep.rs` reads `.dc`; `.meas dc` is in `import/measure.rs`.
- `Circuit::sweep_point` (core) finds the operating point from the previous point.
- `cli/src/dc_cmd.rs` runs the points and writes the CSV. A parameter value builds the netlist again.

## Rejected

- One plain Newton solve per point: jumps to another state in circuits with hysteresis.
- 1 pF at every node for every point: not needed for most circuits, changes the last digits.

## Tests

- `cargo test --release -p lohuwika-cli --test dc_sweep`: 16 passed.
- Fast tests of core, spice, cli: only `unsupported_directive_is_rejected` failed, see TC-064-1.

## Test changes

- TC-064-1: `unsupported_directive_is_rejected` uses `.ac` instead of `.dc`, which works now.
