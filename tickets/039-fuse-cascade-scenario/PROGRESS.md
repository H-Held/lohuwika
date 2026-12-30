# 039 - Progress

Updated: 2026-12-30 16:22 UTC

## State

Command, report, example, tests and docs are done. Left: full run, CI on Linux and Windows, merge.

## Next step

Full run on the state with dev and the batch of 355 and 356, then the merge.

## Decisions and assumptions

- 2026-12-30: the runner reads a scenario file; board, copper and air stay in the usual layout config. Source and fuses
  come only from the scenario, so one config serves all three boards.
- 2026-12-30: fuse element with the equations and values of the part of 038, solved exactly over a step with constant
  current. `FuseElement::t_blow` is the reference in the tests (0.1 %).
- 2026-12-30: resistance of the fuses is relaxed by its own slope. Without it current and resistance swing around the solution.
- 2026-12-30: steps of at most 10 K in an element. `edge`, first blow: 4.643 s; with steps of 0.02 s 4.680 s (0.8 %); with a
  grid of 1 mm 4.709 s (1.4 %).
- 2026-12-30: distance screw to fuses about 100 mm. Reason: closer, a centred screw does not give equal currents within 1 %.
- 2026-12-30: the report marks every fuse value as "datasheet" (time windows quoted from ISO 8820-3) or "assumed" (`r_cold`,
  `r_th`, `c_th`, zinc). The marks come from the part file. No value was added or invented.
- 2026-12-30: C4 with copper of 7 mm instead of a changed solver: the currents are equal within 0.2 %, no fuse blows, the check
  of `edge` fails.
- 2026-12-30: `edge` in 10 s without the coupling (C3): no blow. F1 carries 30.33 A when it blows; the element holds about 30.5 A
  for ever at 25 °C. The cascade needs the heat of the board.

## Rejected approaches

- Simulation with the netlist engine and a board as a resistor network: no heat of the board, slower.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test scenario` | 22 tests pass (14 fast, 5 medium, 3 slow) |
| `--test thermal`, `--test dc`, `--test doc` | 32, 24, 7 passed |
| `cargo test --release -p lohuwika-cli --test layout_cli --test test_pairs --test examples` | 20, 3, 10 passed |
| clippy of both crates | clean |

## Test changes

None.

## Open problems

- Windows: only through CI.
- No fuse was measured (needs hardware).
