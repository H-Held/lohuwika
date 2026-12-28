# 037 - Progress

Updated: 2026-12-23 14:08 UTC

## State

- `ticket/113-live-placement-analysis` merged (local, not pushed).
- Tool `thermal` works: `crates/lohuwika-layout/src/thermal/` (`config.rs`, `model.rs`, `mod.rs`, `output.rs`),
  viewer with temperature and time slider, CLI options, docs, tests for C1 to C18.
- `dc` paints once for a run and takes a start voltage; its own results stay the same.

## Next step

Coordinator: the two test changes below, full test run, commit, merge.

## Decisions and assumptions

- 2026-12-23: new option `--csv <file>`. The ticket wants a CSV but names no option.
- 2026-12-23: the config has the keys `h`, `emissivity`, `ambient_c`, `tempco`, `dt` and the materials in `[thermal]`,
  heat sinks and screws in `[[fixed_temperature]]`. Heat capacities 3.45e6 and 2.0e6 J/(m³·K) are assumed, usual values.
- 2026-12-23: `--steady` alone gives only the final state; with `--t-end` it follows the run.
- 2026-12-23: the energy balance takes the input from the ports (V·I) and the config, the rest from the temperatures.
- 2026-12-23: E0911 is raised as soon as a round of the coupling passes 1000 °C, also when it has not converged yet.
- 2026-12-23: hook for 038: `Thermal::heat` puts the loss of a `[[dc_element]]` half into each pad.
- 2026-12-23: cells outside of the outline and in cutouts are no board; without a closed outline the whole grid counts (warning).
- 2026-12-23: solver with an incomplete Cholesky factor, only for `thermal`; `dc` keeps its solver and its exact numbers.
- 2026-12-23: limit 5 million cells for `thermal` (E0901).

## Ideas

- The loss of a fuse over time (038) can use the same place as `[[dc_element]]`.

## Rejected approaches

- Diagonal preconditioner as in `dc`: about 330 steps for the current and 85 for the heat per time step, now 58 and 12.
- Longer `dt` as default: the ticket fixes 0.1 s.

## Tests

See the summary table; commands: `cargo test --release -p lohuwika-layout --test thermal` and
`cargo test --release -p lohuwika-cli --test layout_cli --test outputs --test test_pairs`.

## Test changes

Needed, not made (the coordinator decides). Both tests expect the full list of tools; the ticket adds one.

- TC-037-1: `unknown_tool_is_an_error` (`crates/lohuwika-layout/tests/info.rs`): `decoupling, stray)` becomes
  `decoupling, stray, thermal)`; code and exit unchanged. Same reason as TC-036-1, TC-046-1.
- TC-037-2: `kelvin_through_the_cli` (`crates/lohuwika-cli/tests/layout_cli.rs`): the same text. Same reason as TC-110-2.

## Open problems

- The view was not opened in a browser here (no Chromium).
- The board `fin` is written by a script and was not opened in KiCad.
