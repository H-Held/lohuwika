# 047 - Progress

Updated: 2026-12-26 UTC

## State

Implementation, tests C1 to C16, docs done. All `lohuwika-layout` tests pass locally, the browser tests
with an Electron stand-in (see Tests).

## Next step

Merge dev, full test run, SUMMARY.md, archive, merge.

## Decisions and assumptions

- 2026-12-26: `field` without `--freq` stays the 046 tool, byte for byte. `--freq <list>` (syntax of
  049) adds the HF part; `--freq default` gives the default list 1 kHz, 1 MHz, 10 MHz, 100 MHz (R1).
- 2026-12-26: DC in the HF view = `dc::solve` on the PEEC grid (as `hf` at 0 Hz), so DC and
  frequency views compare cell by cell (R2, C11). The full 046 potential view stays.

- 2026-12-26: Near field: each segment a filament on its centre line, plane `nearfield_mm` above the
  top copper surface (filament depth + t/2 below it). C3 reference uses the same geometry.
- 2026-12-26: Hotspot rules (assumed): carries current = 10 % of the largest port current; return
  path = less than 50 % of the track current back within 2 mm; slot crossing = gap in the reference
  layer under the track with copper before and after; reference layer = nearest other layer with
  copper under half of the samples; samples 2 mm from track ends. Layer change: no via of another net
  within 1 mm centre to centre that spans the same layers.
- 2026-12-26: C1/C2 on the new board `return_detour`: on `return_paths` 74 % of the DC return already
  runs under the track, so its DC maximum is under the track too (C2 cannot hold there). C1 runs on
  both boards.
- 2026-12-26: E0943 is raised by `field --freq` (`src/field/emc.rs`), not by the config parser;
  without `--freq` the value is not used. `--freq ""` reaches the tool on the CLI (was a usage error).
- 2026-12-26: Limits in `tests/data/emc_limits.txt`, not in the protected `tests/oracle/` (as 049).

## Rejected approaches

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-layout --no-fail-fast` with `LOHUWIKA_TEST_BROWSER` = Electron 42 wrapper (`--dump-dom` stand-in, local only) | all 19 binaries ok; field 22 passed incl. the 4 browser tests of 046 and `t047_...` |
| C4 by temporary change (`den` with sqrt of the distances) | `c3_...` fails (236.2 A/m against 155.6), reverted |
| C16 by temporary change (wall clock comment in the HTML) | `c7_c16_...` fails `HTML differs`, reverted |
| time classes, release, median of 3 | `c7_c16` 2.03 s -> `speed_medium`; all other emc tests <= 1.2 s; `t047_...` 1.4 s |

## Test changes

- TC-047-1 `hf.rs::freq_belongs_to_hf_and_hf_needs_it`, TC-047-2 `layout_cli.rs::hf_through_the_cli`:
  E0706 text `--freq is an option of the tools hf and field`. TC-047-3
  `doc.rs::doc_covers_the_field_tool_and_its_codes`: codes of `src/field` get E0943, E0944. Details:
  docs/TEST_CHANGES.md.

## Open problems
