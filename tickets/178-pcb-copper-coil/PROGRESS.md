# 178 - Progress

Updated: 2026-12-29 23:00 UTC

## State

Committed on the ticket branch, `dev` of 2026-12-28 is merged: tool `layout coil`, `.board` and `coil=` in all commands, tests, docs, example.

- 2026-12-29: everything is committed and pushed. CI run 52628567575: Linux and `cargo deny` green. Windows: only the 5 tests of `lohuwika-mcp --test mcp_http` fail, as on `dev` (LoHuWiKa#342). Cargo stops there, so the crates after `lohuwika-mcp` did not run on Windows.

## Next step

Merge `dev`, full test run (all time classes), `SUMMARY.md`, merge into `dev`. Waits for LoHuWiKa#342: until then Windows CI is red.

## Decisions and assumptions

- 2026-12-23: The tool uses the raster and the equations of `dc`. The resistance is the one of `dc`, also with its error
  at steps of the grid. Tracks at an angle with few cells get a warning.
- 2026-12-23: Direct solver (narrow band) only for `coil`. A spiral with 45 000 cells needs so many iterations of
  `dc::solver::cg` that a run took 237 s, now under 4 s. `dc` itself keeps `cg`, its results stay.
- 2026-12-23: Only the net of the coil is on the grid, cells as in `dc`. The board can be large.
- 2026-12-23: Limits: 150 000 copper cells (E1484), 4 million grid cells (E0901). Both before the solution.
- 2026-12-23: New codes that the ticket does not name: E1485 (both ends on two common nets), E1486 (the grid closes a gap, or an
  end has no cell), E1487 (`--netlist`), E1488 (nobody resolved `.board`), E1489 (wrong `.board` or `coil=`).
- 2026-12-23: Values enter at the level of the `Deck` (`lohuwika_spice::board::resolve`). `lohuwika-spice` does not know
  `lohuwika-layout`. A deck that nobody resolved is an error.
- 2026-12-23: The element stays one device with a series resistance (`FlatElement::series_ohms`). `--mc`, `.tol` and drift faults
  change the inductance only.
- 2026-12-23: One `.board` line per netlist, not in a `.subckt`.
- 2026-12-23: Only coils in use are computed. Board and config are always read.
- 2026-12-28: `layout hf` (LoHuWiKa#049) came in with the same formulas for partial inductances. The own copy is gone, `coil` uses
  `peec::partial`. A test compares both tools: same values at 1 kHz.

## Ideas

- Exact share of the copper in cells at the edge: better resistance for arcs and tracks at an angle, also for `dc`.
- The gap check (E1486) for `dc`: there the grid closes a gap without a message.
- Coupling between two coils (`K`): the energy sum gives it.

## Rejected approaches

- Polygons cut into bars along the track: does not work for zones.
- Conjugate gradients for the coil: iterations grow with the length of the track.

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --test coil` | 21 passed; 0 failed |
| `cargo test --release -p lohuwika-cli --test pcb_coils` | 13 passed; 0 failed |
| `cargo test --release -p lohuwika-spice --test board` | 4 passed; 0 failed |
| all tests of `lohuwika-layout`, `lohuwika-spice` and `lohuwika-cli` after the merge of `dev`, without `speed_medium` and `speed_slow` | 2501 passed; 4 failed: the browser tests of `tests/field.rs`, no Chromium here |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |

## Test changes

TC-178-1 and TC-178-2 in `docs/TEST_CHANGES.md`: the list of layout tools gets `coil`. Own commit.

## Open problems

- Test boards are written by a script and were not opened in KiCad.
- No comparison with a measured coil or another field solver, only with `layout hf`.
- `dc` takes the box of an arc from its three points. A board without an outline can lose the part of an arc
  outside of it. The tool `coil` is not affected. Not changed: outside of this ticket.
