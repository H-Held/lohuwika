# 037 - Summary

- Result: `lohuwika layout thermal` calculates the temperature of a board over time or its final state, together with the currents
  (copper tempco). Output: text, JSON, CSV per time step, images, viewer with temperature and time slider.
- Merged into: dev, in one batch with 083, 178, 218. Version impact: Y.
- Last complete progress: `tickets/037-pcb-thermal/PROGRESS.md` at commit `3c0883d9`.

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | New option `--csv <file>` | the ticket wants a CSV but names no option |
| 2026-12-23 | Config: `[thermal]` (`h`, `emissivity`, `ambient_c`, `tempco`, `dt`, materials), `[[heat_source]]`, `[[fixed_temperature]]` | not named in the ticket. Heat capacities 3.45e6 and 2.0e6 J/(m³·K) are assumed, usual values |
| 2026-12-23 | `--steady` alone gives only the final state, with `--t-end` it follows the run | two separate questions |
| 2026-12-23 | Energy balance: input from the ports (V·I) and the config, the rest from the temperatures | independent of the sum of the losses |
| 2026-12-23 | E0911 as soon as a round of the coupling passes 1000 °C | the model is not valid there, converged or not |
| 2026-12-23 | Cells outside of the outline are no board; without a closed outline the whole grid counts (warning) | not in the ticket |
| 2026-12-23 | Solver with incomplete Cholesky factor only for `thermal`; limit 5 million cells (E0901) | `dc` keeps its solver and its exact numbers |
| 2026-12-30 | `dc::solve_nodes` takes the start voltage and stop of `thermal` or the own solver of `coil` (178) | both tickets changed the same function; each keeps its behaviour |

## Rejected approaches

- Diagonal preconditioner as in `dc`: about 330 steps for the current and 85 for the heat per time step, now 58 and 12.
- Longer `dt` as default: the ticket fixes 0.1 s.

## Tests

| Command | Result |
|---|---|
| `cargo test --workspace --release --locked --no-fail-fast` at `3cacef9d` (batch of 037, 083, 178, 218 on `dev` with 113 and 342; Linux, local) | 4127 passed, 4 failed, 26 ignored; the 4 are the known `lohuwika-layout --test field` browser tests (no headless Chromium here); they pass in the CI |
| CI 52725063173 at `3cacef9d` | cargo deny, `ubuntu-latest` and `windows-latest` green |
| fmt, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo deny check` | pass (CI) |

C1 to C18: `lohuwika-layout/tests/thermal.rs`, `layout_cli.rs`, `outputs.rs`. Runtime of C4 (`c4_hot_copper_evens_the_currents`): 3.8 s.

## Test changes

- TC-037-1, TC-037-2: the expected list of layout tools gets `thermal`; code and exit unchanged.

## Not verified, open points

- 51 200 cells on a busy machine: 60 s took 88 s, 300 s took 6 minutes at the default `dt`. Larger `dt` or `grid_mm` help.
- The board `fin` is written by a script and was not opened in KiCad. The view was not looked at in a browser.
- `lohuwika-mcp` has no tool for `thermal`; not part of this ticket. Hook for 038: `Thermal::heat`.
