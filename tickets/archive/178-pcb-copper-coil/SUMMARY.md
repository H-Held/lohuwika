# 178 - Summary

- Result: `lohuwika layout coil` gives L and R of a piece of copper between two ends. A netlist takes it with `.board "<file>"` and
  `L1 a b coil=<name>`, in every command; `--netlist` writes one subcircuit per coil.
- Merged into: dev, in one batch with 037, 083, 218. Version impact: Y.
- Last complete progress: `tickets/178-pcb-copper-coil/PROGRESS.md` at commit `19a2bddb`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | Raster and equations of `dc`; tracks at an angle with few cells get a warning | same resistance as `dc`, also its error at steps of the grid |
| 2026-12-23 | Direct solver only for `coil` | a spiral with 45 000 cells took 237 s with `dc::solver::cg`, now under 4 s; `dc` keeps its results |
| 2026-12-23 | Limits: 150 000 copper cells (E1484), 4 million grid cells (E0901), both before the solution | C16: no large memory use |
| 2026-12-23 | New codes E1485 to E1489 | cases that the ticket does not name |
| 2026-12-23 | Values enter at the `Deck` (`lohuwika_spice::board::resolve`); a deck that nobody resolved is E1488 | `lohuwika-spice` does not know `lohuwika-layout`; no command ignores `.board` |
| 2026-12-23 | One device with a series resistance; `--mc`, `.tol` and drift change the inductance only | an extra node would change all outputs |
| 2026-12-23 | One `.board` per netlist, not in a `.subckt`; only coils in use are computed | not in the ticket |
| 2026-12-28 | `coil` uses `peec::partial` of 049 | same formulas; a test compares both tools at 1 kHz |
| 2026-12-30 | `lohuwika live` (113) and `robust` (324) read netlists through `boards` | a test refuses every command that does not |

## Rejected approaches

- Polygons cut into bars along the track: does not work for zones.
- Conjugate gradients for the coil: iterations grow with the length of the track.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `3cacef9d` (batch of 037, 083, 178, 218 on `dev` with 113 and 342; Linux, local) | 4127 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52725063173 at `3cacef9d` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |

C1 to C21: `lohuwika-layout/tests/coil.rs`, `lohuwika-cli/tests/pcb_coils.rs`, `lohuwika-spice/tests/board.rs`. The new test
`a_source_gives_the_values` failed on Windows at first (CI 52722254451): its helper doubled the `\` of a path. Corrected in
`72df0a09`, expected value unchanged; the test was never on `dev`.

## Test changes

- TC-178-1, TC-178-2: the expected list of layout tools gets `coil`; code and exit unchanged.

## Not verified, open points

- Test boards are written by a script and were not opened in KiCad. No comparison with a measured coil.
- `dc` can lose the part of an arc outside of the box of its three points on a board without an outline. `coil` is not affected.
