# 358 - Progress

Updated: 2026-12-30

## State

Pass, option, notice, tests and docs are done. Hook: `table.rs`, `solve`. Pass: `reduce.rs`. Nets that are needed:
`keep_signals` in `import/measure.rs`.

## Next step

Coordinator: board row, full test run of the workspace, merge.

## Decisions and assumptions

- 2026-12-30: the caller's circuit stays; the run gets a smaller copy and `FullRows` gives full rows back. So
  measurements, ratings, stored results and `.step` with changed values work unchanged.
- 2026-12-30: formulas of a device are behind an `Rc` now, so that the copy can share them. The public types
  `Behaviour` and `BehaviourGrad` are the same. One word changed in `compiled/run.rs` (`as_ref` to `as_deref`).
- 2026-12-30: a left out node loses its 1e-12 S of the operating point. Limit: a tenth of `reltol` for all of them
  together, with the best path to ground as upper bound of the resistance (true for resistors and sources).
- 2026-12-30: no lock on `dev` and no push, by order of the coordinator.

## Ideas

- `--save` could skip the calculation of columns that nobody reads.
- On by default needs Henry: results change in the last digits.

## Rejected approaches

- Leave the circuit unchanged without `.save`: no gain for most netlists, and the divider is exact.
- Inductors: see `rd.md`, "Out of scope".

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release --locked -p lohuwika-core --no-fail-fast` | sum: 642 passed, 0 failed, 2 ignored |
| `cargo test --release --locked -p lohuwika-spice -p lohuwika-cli --no-fail-fast` | sum: 2308 passed, 0 failed, 7 ignored |
| `cargo test --release --locked -p lohuwika-core --test reduce` | 21 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --test reduce` | 9 passed; 0 failed |
| `cargo clippy --release -p lohuwika-core -p lohuwika-spice -p lohuwika-cli --all-targets --locked -- -D warnings` | no warnings |
| `cargo fmt --all --check` | clean |
| suite50, option off, against a build without this change | 50 of 50 output files the same bytes |

Not run: the other crates of the workspace. Benchmark: table in `docs/api/reduce.md`, measured alone under a lock.

## Test changes

None.

## Open problems

- `unknowns` of `--timing` counts the nodes of the netlist, not of the smaller circuit.
