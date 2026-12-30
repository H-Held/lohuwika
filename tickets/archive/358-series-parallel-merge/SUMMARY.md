# 358 - Summary

- Result: `.options reduce=1` merges resistors in series, resistors and capacitors in parallel before a transient. Off by default. [docs/api/reduce.md](../../../docs/api/reduce.md).
- Merged into: dev, in one batch (221, 358, 359)
- Version impact: Y
- Last complete progress: commit `eaa3a4d0`, `tickets/358-series-parallel-merge/PROGRESS.md`

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-30 | The run gets a smaller copy, left out nodes come back from the divider | all columns stay |
| 2026-12-30 | Off by default | results change in the last digits; most circuits gain nothing |
| 2026-12-30 | Nodes and currents that something needs stay | table of cases in the docs |

## Measured

Plan and solve, median of 9, off / on in ms: 100 R in series 3.08 / 1.32, 100 C in parallel 1.44 / 0.75, CMOS counter 1648 / 1157
(noisy machine), 4-phase buck 937 / 941, PCB coil 2.59 / 2.66. Largest difference at switching edges 1.4 %, with `reltol=1e-5`
0.045 %. Option off: 50 of 50 outputs of suite50 with the same bytes.

## Rejected approaches

- No merge without `.save`: no gain for most netlists. Inductors: see `rd.md`.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` (batch of 221, 358, 359 with `dev`, Windows) | sum: 4114 passed; 0 failed; 20 ignored |
| `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` | clean |
| `cargo test --release --locked -p lohuwika-core --test reduce` | 21 passed; 0 failed |
| `cargo test --release --locked -p lohuwika-cli --test reduce` | 9 passed; 0 failed |

## Test changes

None.

## Not verified, open points

- `unknowns` of `--timing` counts the nodes of the netlist, not of the smaller circuit.
