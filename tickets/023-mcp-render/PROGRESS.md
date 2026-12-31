# 023 - Progress

Updated: 2026-12-31 02:50 UTC

## State

Done: code, tests, docs, changelog, also of 376 and 377 (one branch: they share `schematic.rs` and the tests of the crate).

## Next step

Batch with 074 and 114: full run, CI, merge.

## Decisions and assumptions

- 2026-12-31: no `file` argument: the tools show the project open in KiCad, like `run_erc`.
- 2026-12-31: `--pages` of `kicad-cli sch export svg` 10.0.8 gives only the root sheet: all sheets are drawn, the wanted one is picked by its
  file name.
- 2026-12-31: `kicad-cli` gets only copies: it writes a `.kicad_prl` next to its input.
- 2026-12-31: a missing or cut sheet is an error. `kicad-cli` leaves it out without a word.
- 2026-12-31: `scale` is pixels per mm and may be left out.
- 2026-12-31: an area that only touches or overlaps the board is allowed, also without an outline.
- 2026-12-31: `resvg` 0.45 without text, fonts and raster images: KiCad draws text as lines.
- 2026-12-31: the size in the answer comes from the PNG: KiCad 10.0.8 gives 1264 x 928 px in 3D when asked for 1280 x 960.

## Test changes

TC-023-1, TC-376-1, TC-377-1.
